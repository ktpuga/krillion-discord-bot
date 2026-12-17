use std::{env, net::SocketAddr, time::Duration};

use anyhow::{Context, ensure};
use axum::{
    Json,
    extract::{FromRequestParts, State},
    http::{StatusCode, header::AUTHORIZATION, request::Parts},
};
use chrono::Utc;
use krillion_storage::User;
use reqwest::{Client, Response};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::{App, Body, error::*};

pub(super) enum Auth {
    Dev,
    Discord(Discord),
}

pub(super) struct Discord {
    client_id: String,
    client_secret: String,
    guild_id: String,
    http: Client,
    api: String,
}

impl Auth {
    #[cfg(test)]
    pub(super) fn fixture(api: String) -> Self {
        Auth::Discord(Discord {
            client_id: "123".into(),
            client_secret: "test-client-secret".into(),
            guild_id: "456".into(),
            http: Client::builder().no_proxy().build().unwrap(),
            api,
        })
    }

    pub(super) fn from_env(bind: SocketAddr) -> anyhow::Result<Self> {
        let dev = env::var("DEV_AUTH")
            .unwrap_or_else(|_| "false".into())
            .parse::<bool>()
            .context("DEV_AUTH must be true or false")?;
        if dev {
            ensure!(
                env::var("APP_ENV").as_deref() == Ok("development") && bind.ip().is_loopback(),
                "DEV_AUTH requires APP_ENV=development and a loopback BIND_ADDR"
            );
            eprintln!(
                "Development login is enabled. Do not expose this instance via a proxy or tunnel."
            );
            return Ok(Self::Dev);
        }
        let client_id = env::var("DISCORD_CLIENT_ID").context("Missing DISCORD_CLIENT_ID")?;
        let client_secret =
            env::var("DISCORD_CLIENT_SECRET").context("Missing DISCORD_CLIENT_SECRET")?;
        let guild_id = env::var("DISCORD_GUILD_ID").context("Missing DISCORD_GUILD_ID")?;
        ensure!(
            !client_secret.trim().is_empty() && is_id(&client_id) && is_id(&guild_id),
            "Supply a Discord secret and numeric client and guild IDs"
        );
        Ok(Self::Discord(Discord {
            client_id,
            client_secret,
            guild_id,
            http: Client::builder()
                .user_agent(concat!("DailyDive/", env!("CARGO_PKG_VERSION")))
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(8))
                .build()?,
            api: "https://discord.com/api/v10".into(),
        }))
    }

    // Sessions issued on a development database cannot be used for Discord login.
    fn token_hash(&self, token: &str) -> String {
        let scope = match self {
            Auth::Dev => "dev",
            Auth::Discord(c) => &c.guild_id,
        };
        format!("{:x}", Sha256::digest(format!("{scope}:{token}")))
    }
}

fn is_id(s: &str) -> bool {
    s.bytes().all(|c| c.is_ascii_digit()) && s.parse::<u64>().is_ok_and(|id| id != 0)
}

pub(super) struct Session(pub User);

impl FromRequestParts<App> for Session {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self> {
        let token = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .filter(|v| !v.is_empty())
            .ok_or(UNAUTHORIZED)?;
        let hash = app.auth.token_hash(token);
        let user = app
            .storage
            .session_user(&hash, Utc::now().timestamp_millis())
            .await?
            .ok_or(UNAUTHORIZED)?;
        Ok(Session(user))
    }
}

async fn login(
    app: &App,
    id: &str,
    name: &str,
    access_token: Option<String>,
) -> Result<Json<Value>> {
    let user = app.storage.upsert_user(id, name).await?;
    let token = Uuid::new_v4().to_string();
    let expires = Utc::now().timestamp_millis() + 30 * 60_000;
    app.storage
        .create_session(&user.id, &app.auth.token_hash(&token), expires)
        .await?;
    Ok(Json(
        json!({"sessionToken":token,"accessToken":access_token,"user":user}),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DevRequest {
    name: String,
}

pub(super) async fn dev(State(app): State<App>, body: Body<DevRequest>) -> Result<Json<Value>> {
    if !matches!(app.auth.as_ref(), Auth::Dev) {
        return Err(NOT_FOUND);
    }
    let Json(request) = body.map_err(|_| INVALID)?;
    let name = request.name.trim();
    if name.is_empty() || name.chars().count() > 32 || name.chars().any(char::is_control) {
        return Err(INVALID);
    }
    login(&app, &format!("dev:{name}"), name, None).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DiscordRequest {
    code: String,
}

#[derive(Deserialize)]
struct OAuthToken {
    access_token: String,
}

#[derive(Deserialize)]
struct DiscordUser {
    id: String,
    username: String,
    global_name: Option<String>,
}

#[derive(Deserialize)]
struct Member {
    nick: Option<String>,
    pending: Option<bool>,
    user: Option<DiscordUser>,
}

async fn decode<T: serde::de::DeserializeOwned>(
    response: reqwest::Result<Response>,
    membership: bool,
) -> Result<T> {
    let response = response.map_err(|_| DISCORD_UNAVAILABLE)?;
    match response.status() {
        StatusCode::OK => response.json().await.map_err(|_| DISCORD_UNAVAILABLE),
        StatusCode::FORBIDDEN | StatusCode::NOT_FOUND if membership => Err(FORBIDDEN),
        StatusCode::BAD_REQUEST | StatusCode::UNAUTHORIZED => Err(UNAUTHORIZED),
        _ => Err(DISCORD_UNAVAILABLE),
    }
}

pub(super) async fn discord(
    State(app): State<App>,
    body: Body<DiscordRequest>,
) -> Result<Json<Value>> {
    let Auth::Discord(cfg) = app.auth.as_ref() else {
        return Err(NOT_FOUND);
    };
    let Json(request) = body.map_err(|_| INVALID)?;
    if request.code.trim().is_empty() || request.code.len() > 1024 {
        return Err(INVALID);
    }
    let exchange = cfg
        .http
        .post(format!("{}/oauth2/token", cfg.api))
        .form(&[
            ("client_id", cfg.client_id.as_str()),
            ("client_secret", cfg.client_secret.as_str()),
            ("grant_type", "authorization_code"),
            ("code", request.code.as_str()),
        ])
        .send()
        .await;
    let token: OAuthToken = decode(exchange, false).await?;
    let get = |path: &str| {
        cfg.http
            .get(format!("{}{}", cfg.api, path))
            .bearer_auth(&token.access_token)
    };
    let user: DiscordUser = decode(get("/users/@me").send().await, false).await?;
    if !is_id(&user.id) {
        return Err(DISCORD_UNAVAILABLE);
    }
    let path = format!("/users/@me/guilds/{}/member", cfg.guild_id);
    let member: Member = decode(get(&path).send().await, true).await?;
    if member.pending == Some(true) || member.user.is_some_and(|u| u.id != user.id) {
        return Err(FORBIDDEN);
    }
    let name = member.nick.or(user.global_name).unwrap_or(user.username);
    login(&app, &user.id, &name, Some(token.access_token)).await
}
