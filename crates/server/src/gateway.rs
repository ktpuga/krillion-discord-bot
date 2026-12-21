use std::time::Duration;

use anyhow::Context;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::{connect_async, tungstenite::Message};

use super::{App, bot, cards, presence::PresenceTracker};

const MESSAGE_INTENTS: u32 = (1 << 9) | (1 << 15); // GUILD_MESSAGES | MESSAGE_CONTENT

fn websocket_url(base: &str) -> anyhow::Result<String> {
    let mut url = reqwest::Url::parse(base)?;
    if url.scheme() != "wss" {
        anyhow::bail!("Discord returned an invalid Gateway URL scheme");
    }
    if url.path().is_empty() {
        url.set_path("/");
    }
    url.set_query(Some("v=10&encoding=json"));
    Ok(url.to_string())
}

pub(super) async fn run(app: App) {
    let http = reqwest::Client::new();
    let mut presence = PresenceTracker::from_env();
    let mut session_id: Option<String> = None;
    let mut resume_url: Option<String> = None;
    let mut sequence: Option<i64> = None;
    loop {
        if let Err(error) = connect(
            &app,
            &http,
            &mut presence,
            &mut session_id,
            &mut resume_url,
            &mut sequence,
        )
        .await
        {
            eprintln!("Discord Gateway disconnected: {error}");
            if error
                .to_string()
                .starts_with("Gateway configuration rejected")
            {
                break;
            }
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}

async fn connect(
    app: &App,
    http: &reqwest::Client,
    presence: &mut PresenceTracker,
    session_id: &mut Option<String>,
    resume_url: &mut Option<String>,
    sequence: &mut Option<i64>,
) -> anyhow::Result<()> {
    let url = if let Some(url) = resume_url.as_ref() {
        url.clone()
    } else {
        let gateway: Value = http
            .get("https://discord.com/api/v10/gateway/bot")
            .header("Authorization", format!("Bot {}", app.discord_bot_token))
            .send()
            .await
            .context("requesting Discord Gateway URL")?
            .error_for_status()
            .context("requesting Discord Gateway URL")?
            .json()
            .await?;
        gateway["url"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("missing Gateway URL"))?
            .to_owned()
    };
    let (mut socket, _) = connect_async(websocket_url(&url)?)
        .await
        .context("opening Discord Gateway WebSocket")?;
    let hello = socket
        .next()
        .await
        .ok_or_else(|| anyhow::anyhow!("Gateway closed before Hello"))??;
    let hello: Value = serde_json::from_str(hello.to_text()?)?;
    let interval = hello["d"]["heartbeat_interval"]
        .as_u64()
        .ok_or_else(|| anyhow::anyhow!("missing heartbeat interval"))?;
    if hello["op"] != 10 {
        anyhow::bail!("expected Gateway Hello");
    }
    let identify = if let (Some(session), Some(seq)) = (session_id.as_ref(), *sequence) {
        json!({"op":6,"d":{"token":app.discord_bot_token,"session_id":session,"seq":seq}})
    } else {
        json!({"op":2,"d":{"token":app.discord_bot_token,"intents":MESSAGE_INTENTS | presence.intent(),"properties":{"os":"linux","browser":"krillion","device":"krillion"}}})
    };
    socket
        .send(Message::Text(identify.to_string().into()))
        .await?;
    let mut heartbeat = tokio::time::interval(Duration::from_millis(interval));
    heartbeat.tick().await;
    let mut awaiting_ack = false;
    loop {
        tokio::select! {
            _ = heartbeat.tick() => {
                if awaiting_ack { anyhow::bail!("Gateway heartbeat not acknowledged"); }
                socket.send(Message::Text(json!({"op":1,"d":sequence}).to_string().into())).await?;
                awaiting_ack = true;
            }
            incoming = socket.next() => {
                let Some(incoming) = incoming else { anyhow::bail!("Gateway closed"); };
                let incoming = incoming?;
                if let Message::Close(Some(frame)) = &incoming {
                    let code = u16::from(frame.code);
                    if matches!(code, 4004 | 4013 | 4014) {
                        anyhow::bail!("Gateway configuration rejected (close code {code}); check the bot token and enabled Gateway intents (Message Content and Guild Presences)");
                    }
                    anyhow::bail!("Gateway closed (code {code})");
                }
                if !incoming.is_text() { continue; }
                let event: Value = serde_json::from_str(incoming.to_text()?)?;
                if let Some(seq) = event["s"].as_i64() { *sequence = Some(seq); }
                match event["op"].as_i64() {
                    Some(0) => match event["t"].as_str() {
                        Some("READY") => {
                            presence.clear();
                            *session_id = event["d"]["session_id"].as_str().map(str::to_owned);
                            *resume_url = event["d"]["resume_gateway_url"].as_str().map(str::to_owned);
                            eprintln!("Discord Gateway connected");
                        }
                        Some("MESSAGE_CREATE") => handle_message(app, http, &event["d"]).await,
                        Some("PRESENCE_UPDATE") => presence.handle(app, http, &event["d"]).await,
                        _ => {}
                    },
                    Some(1) => {
                        socket.send(Message::Text(json!({"op":1,"d":sequence}).to_string().into())).await?;
                        awaiting_ack = true;
                    }
                    Some(7) => anyhow::bail!("Gateway requested reconnect"),
                    Some(9) => {
                        *session_id = None;
                        *resume_url = None;
                        *sequence = None;
                        anyhow::bail!("Gateway session invalidated");
                    }
                    Some(11) => awaiting_ack = false,
                    _ => {}
                }
            }
        }
    }
}

async fn handle_message(app: &App, http: &reqwest::Client, message: &Value) {
    let Some(guild) = message["guild_id"].as_str() else {
        return;
    };
    if guild != app.discord_guild_id || message["author"]["bot"] == true {
        return;
    }
    let Some(raw) = message["content"].as_str() else {
        return;
    };
    if !raw.trim_start().starts_with("Krillion #") {
        return;
    }
    if krillion_domain::parse_shared_score(raw).is_err() {
        return;
    }
    let Some(message_id) = message["id"].as_str() else {
        return;
    };
    let Some(channel_id) = message["channel_id"].as_str() else {
        return;
    };
    let Some(user_id) = message["author"]["id"].as_str() else {
        return;
    };
    let user_name = message["member"]["nick"]
        .as_str()
        .or_else(|| message["author"]["global_name"].as_str())
        .or_else(|| message["author"]["username"].as_str())
        .unwrap_or("Diver");
    match app.storage.claim_score_message(message_id).await {
        Ok(true) => {}
        Ok(false) => return,
        Err(error) => {
            eprintln!("message claim failed: {error}");
            return;
        }
    }
    let avatar = message["author"]["avatar"].as_str();
    let reply = match bot::submit_score(
        app,
        guild,
        user_id,
        user_name,
        raw,
        avatar,
        Some(channel_id),
        false,
    )
    .await
    {
        Ok(reply) => reply,
        Err(error) => error,
    };
    let image = async {
        let day = chrono::Utc::now()
            .with_timezone(&chrono_tz::America::New_York)
            .date_naive()
            .to_string();
        let rows = app.storage.score_cards(guild, &day).await?;
        let entry = rows
            .iter()
            .find(|row| row.user_id == user_id)
            .ok_or_else(|| anyhow::anyhow!("submitted score missing"))?;
        cards::personal_png(http, entry).await
    }
    .await;
    let result = match image {
        Ok(png) => cards::post_png(app, http, channel_id, &reply, png, Some(message_id)).await,
        Err(error) => {
            eprintln!("personal score card failed: {error}");
            http.post(format!("https://discord.com/api/v10/channels/{channel_id}/messages"))
                .header("Authorization", format!("Bot {}", app.discord_bot_token))
                .json(&json!({"content":reply,"message_reference":{"message_id":message_id,"channel_id":channel_id,"guild_id":guild,"fail_if_not_exists":false},"allowed_mentions":{"parse":[]}}))
                .send().await.and_then(reqwest::Response::error_for_status).map(|_| ()).map_err(Into::into)
        }
    };
    if let Err(error) = result {
        eprintln!("Discord score reply failed: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::websocket_url;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;

    #[test]
    fn gateway_url_has_root_path_and_one_query_string() {
        let expected = "wss://gateway.discord.gg/?v=10&encoding=json";
        assert_eq!(websocket_url("wss://gateway.discord.gg").unwrap(), expected);
        assert_eq!(
            websocket_url("wss://gateway.discord.gg/").unwrap(),
            expected
        );
        assert_eq!(
            websocket_url("wss://gateway.discord.gg/?v=9&encoding=etf").unwrap(),
            expected
        );
        let request = expected.into_client_request().unwrap();
        assert_eq!(
            request.uri().path_and_query().unwrap().as_str(),
            "/?v=10&encoding=json"
        );
        assert!(websocket_url("https://gateway.discord.gg").is_err());
    }
}
