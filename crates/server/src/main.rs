mod auth;
mod bot;
mod cards;
mod error;
mod gateway;
mod presence;
#[cfg(test)]
mod tests;

use std::{env, net::SocketAddr, sync::Arc};

use anyhow::Context;
use axum::{
    Json, Router,
    extract::{
        DefaultBodyLimit, Path, State,
        rejection::{JsonRejection, PathRejection},
    },
    http::{HeaderValue, StatusCode, header::CACHE_CONTROL},
    routing::{get, post},
};
use chrono::{DateTime, Utc};
use chrono_tz::America::New_York;
use krillion_domain::{MAX_ANSWER_CHARS, ROUND_COUNT, ROUND_MS};
use krillion_storage::{Attempt, Storage};
use serde::Deserialize;
use serde_json::{Value, json};
use tower_http::set_header::SetResponseHeaderLayer;

use auth::{Auth, Session};
use error::{ApiError, INVALID, NOT_FOUND, Result};

#[derive(Clone)]
struct App {
    storage: Storage,
    auth: Arc<Auth>,
    discord_public_key: String,
    activity_url: String,
    discord_guild_id: String,
    discord_bot_token: String,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    match dotenvy::dotenv() {
        Ok(_) => (),
        Err(e) if e.not_found() => (),
        Err(_) => anyhow::bail!("Could not load .env"),
    }
    let bind: SocketAddr = env::var("BIND_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:3000".into())
        .parse()
        .context("Invalid BIND_ADDR")?;
    let auth = Arc::new(Auth::from_env(bind)?);
    let db = env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite://dive.db".into());
    let storage = Storage::connect(&db).await?;
    let listener = tokio::net::TcpListener::bind(bind).await?;
    eprintln!("Krillion score bot listening on {}", listener.local_addr()?);
    let discord_public_key = env::var("DISCORD_PUBLIC_KEY").unwrap_or_default();
    let activity_url = env::var("KRILLION_ACTIVITY_URL").unwrap_or_default();
    let discord_guild_id = env::var("DISCORD_GUILD_ID").unwrap_or_default();
    let discord_bot_token = env::var("DISCORD_BOT_TOKEN").unwrap_or_default();
    let app = App {
        storage,
        auth,
        discord_public_key,
        activity_url,
        discord_guild_id,
        discord_bot_token,
    };
    if !app.discord_bot_token.is_empty() {
        tokio::spawn(gateway::run(app.clone()));
        tokio::spawn(cards::run_daily(app.clone()));
    }
    axum::serve(listener, router(app))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}

fn router(state: App) -> Router {
    let interaction_route = Router::new()
        .route("/interactions", post(bot::interaction))
        .with_state(state.clone());
    let api = Router::new()
        .route("/", get(async || NOT_FOUND))
        .route("/health", get(async || Json(json!({"ok":true}))))
        .route("/auth/discord", post(auth::discord))
        .route("/auth/dev", post(auth::dev))
        .route("/daily", get(daily))
        .route("/attempts", post(start))
        .route("/attempts/{id}", get(read))
        .route("/attempts/{id}/rounds/next", post(next))
        .route("/attempts/{id}/rounds/{index}/answer", post(answer))
        .route("/leaderboard/daily", get(leaderboard))
        .method_not_allowed_fallback(async || {
            ApiError(
                StatusCode::METHOD_NOT_ALLOWED,
                "METHOD_NOT_ALLOWED",
                "Method not allowed.",
            )
        })
        .fallback(async || NOT_FOUND)
        .layer(DefaultBodyLimit::max(8192))
        .layer(SetResponseHeaderLayer::overriding(
            CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
        .with_state(state);
    Router::new()
        .merge(interaction_route)
        .nest("/api", api)
        .fallback(async || NOT_FOUND)
}

type Body<T> = std::result::Result<Json<T>, JsonRejection>;
type Params<T> = std::result::Result<Path<T>, PathRejection>;

fn date(now: DateTime<Utc>) -> String {
    now.with_timezone(&New_York).date_naive().to_string()
}

async fn daily(State(app): State<App>, Session(user): Session) -> Result<Json<Value>> {
    let now = Utc::now();
    let day = date(now);
    let daily = app
        .storage
        .daily(&user.id, &day, now.timestamp_millis())
        .await?;
    Ok(Json(json!({
        "date": day,
        "puzzleId": daily.puzzle_id,
        "roundCount": ROUND_COUNT,
        "roundSeconds": ROUND_MS / 1000,
        "attempt": daily.attempt,
        "serverNow": now.timestamp_millis()
    })))
}

async fn start(State(app): State<App>, Session(user): Session) -> Result<Json<Attempt>> {
    let now = Utc::now();
    Ok(Json(
        app.storage
            .start_attempt(&user.id, &date(now), now.timestamp_millis())
            .await?,
    ))
}

async fn read(
    State(app): State<App>,
    Session(user): Session,
    path: Params<String>,
) -> Result<Json<Attempt>> {
    let Path(id) = path.map_err(|_| INVALID)?;
    Ok(Json(
        app.storage
            .read_attempt(&user.id, &id, Utc::now().timestamp_millis())
            .await?,
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Next {
    index: i64,
}

async fn next(
    State(app): State<App>,
    Session(user): Session,
    path: Params<String>,
    body: Body<Next>,
) -> Result<Json<Attempt>> {
    let Path(id) = path.map_err(|_| INVALID)?;
    let Json(Next { index }) = body.map_err(|_| INVALID)?;
    check_index(index)?;
    Ok(Json(
        app.storage
            .next_round(&user.id, &id, index, Utc::now().timestamp_millis())
            .await?,
    ))
}

fn check_index(index: i64) -> Result<()> {
    if !(0..ROUND_COUNT as i64).contains(&index) {
        return Err(INVALID);
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Submission {
    // Require explicit null for a skip. An absent key must not consume a round.
    answer: Value,
}

async fn answer(
    State(app): State<App>,
    Session(user): Session,
    path: Params<(String, i64)>,
    body: Body<Submission>,
) -> Result<Json<Attempt>> {
    let Path((id, index)) = path.map_err(|_| INVALID)?;
    check_index(index)?;
    let Json(submission) = body.map_err(|_| INVALID)?;
    let answer = match &submission.answer {
        Value::Null => None,
        Value::String(s) if s.chars().count() <= MAX_ANSWER_CHARS => Some(s.as_str()),
        _ => return Err(INVALID),
    };
    Ok(Json(
        app.storage
            .answer(&user.id, &id, index, answer, Utc::now().timestamp_millis())
            .await?,
    ))
}

async fn leaderboard(State(app): State<App>, Session(user): Session) -> Result<Json<Value>> {
    let now = Utc::now();
    let day = date(now);
    let entries = app
        .storage
        .leaderboard(&user.id, &day, now.timestamp_millis())
        .await?;
    Ok(Json(json!({"date":day,"entries":entries})))
}
