use axum::{
    Json,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use chrono::{Duration, NaiveDate, Utc};
use chrono_tz::America::New_York;
use ring::signature::{ED25519, UnparsedPublicKey};
use serde_json::{Value, json};

use super::{App, cards};

fn decode_hex<const N: usize>(s: &str) -> Option<[u8; N]> {
    if s.len() != N * 2 {
        return None;
    }
    let mut out = [0; N];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

fn verify(headers: &HeaderMap, body: &[u8], key: &str) -> bool {
    let Some(timestamp) = headers
        .get("x-signature-timestamp")
        .and_then(|v| v.to_str().ok())
    else {
        return false;
    };
    let Ok(seconds) = timestamp.parse::<i64>() else {
        return false;
    };
    if (chrono::Utc::now().timestamp() - seconds).abs() > 300 {
        return false;
    }
    let Some(signature) = headers
        .get("x-signature-ed25519")
        .and_then(|v| v.to_str().ok())
        .and_then(decode_hex::<64>)
    else {
        return false;
    };
    let Some(public_key) = decode_hex::<32>(key) else {
        return false;
    };
    let mut message = timestamp.as_bytes().to_vec();
    message.extend_from_slice(body);
    UnparsedPublicKey::new(&ED25519, public_key)
        .verify(&message, &signature)
        .is_ok()
}

fn response(content: String, ephemeral: bool) -> (StatusCode, Json<Value>) {
    (
        StatusCode::OK,
        Json(
            json!({"type":4,"data":{"content":content,"flags":if ephemeral {64} else {0},"allowed_mentions":{"parse":[]}}}),
        ),
    )
}

fn username(interaction: &Value) -> (String, String) {
    let user = interaction
        .get("member")
        .and_then(|m| m.get("user"))
        .or_else(|| interaction.get("user"));
    let id = user
        .and_then(|u| u.get("id"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let name = interaction
        .get("member")
        .and_then(|m| m.get("nick"))
        .and_then(Value::as_str)
        .or_else(|| {
            user.and_then(|u| u.get("global_name"))
                .and_then(Value::as_str)
        })
        .or_else(|| user.and_then(|u| u.get("username")).and_then(Value::as_str))
        .unwrap_or("Diver")
        .to_owned();
    (id, name)
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn submit_score(
    app: &App,
    guild: &str,
    user_id: &str,
    user_name: &str,
    raw: &str,
    avatar_hash: Option<&str>,
    channel_id: Option<&str>,
    include_result: bool,
) -> Result<String, String> {
    let score = krillion_domain::parse_shared_score(raw).map_err(|error| {
        format!("Could not validate that result: {error} Scores are player-reported; matching emojis only check the total.")
    })?;
    let today = Utc::now().with_timezone(&New_York).date_naive();
    let day = today.to_string();
    let first_today = app
        .storage
        .save_shared_score(
            guild,
            user_id,
            user_name,
            &day,
            &score,
            avatar_hash,
            Utc::now().timestamp_millis(),
        )
        .await
        .map_err(|error| {
            eprintln!("score save failed: {error}");
            "Could not save that score right now.".to_owned()
        })?;
    if let Some(channel_id) = channel_id {
        app.storage
            .record_score_channel(guild, &day, channel_id)
            .await
            .map_err(|error| {
                eprintln!("score channel save failed: {error}");
                "Score saved, but could not record the results channel.".to_owned()
            })?;
    }
    let entries = app
        .storage
        .shared_leaderboard(guild, &day)
        .await
        .map_err(|error| {
            eprintln!("leaderboard refresh failed: {error}");
            "Score saved, but could not load the current standings.".to_owned()
        })?;
    let rank = entries
        .iter()
        .find(|entry| entry.user_id == user_id)
        .map_or(0, |entry| entry.rank);
    let (first_player, player_count) = app
        .storage
        .shared_player_summary(guild, &day)
        .await
        .map_err(|error| {
            eprintln!("player summary failed: {error}");
            "Score saved, but could not load the player count.".to_owned()
        })?;
    let mut message = if include_result {
        format!("**{}'s Krillion result**\n{}\n", user_name, raw.trim())
    } else {
        String::new()
    };
    message.push_str(&format!(
        "**{}** scored **{} points** for Krillion #{} — rank **{}** today.\n",
        user_name, score.score, score.puzzle_number, rank
    ));
    if player_count > 1 {
        let noun = if player_count == 2 { "other" } else { "others" };
        message.push_str(&format!(
            "{} and {} {} are playing today.\n",
            first_player,
            player_count - 1,
            noun
        ));
    } else {
        message.push_str(&format!("{} is playing today.\n", first_player));
    }
    if first_today {
        let days = app.storage.shared_days(guild).await.map_err(|error| {
            eprintln!("streak query failed: {error}");
            "Score saved, but could not load the group streak.".to_owned()
        })?;
        let streak = streak_length(&days, today);
        message.push_str(&format!("Your group is on a {streak} day streak! 🔥🔥🔥\n"));
        let yesterday = (today - Duration::days(1)).to_string();
        let previous = app
            .storage
            .shared_leaderboard(guild, &yesterday)
            .await
            .map_err(|error| {
                eprintln!("yesterday leaderboard failed: {error}");
                "Score saved, but could not load yesterday's results.".to_owned()
            })?;
        if !previous.is_empty() {
            message.push_str("Here are yesterday's results:\n");
            for entry in previous.iter().take(10) {
                message.push_str(&format!(
                    "{}. {} — {} pts\n",
                    entry.rank, entry.username, entry.score
                ));
            }
        }
    }
    message.push_str("Player-reported; not verified by Krillion.");
    Ok(message)
}

pub(super) fn streak_length(days: &[String], today: NaiveDate) -> usize {
    let mut expected = today;
    let mut count = 0;
    for day in days {
        let parsed = NaiveDate::parse_from_str(day, "%Y-%m-%d").ok();
        if parsed.is_some_and(|date| date > today) {
            continue;
        }
        if parsed != Some(expected) {
            break;
        }
        count += 1;
        expected -= Duration::days(1);
    }
    count
}

async fn run_command(app: &App, interaction: &Value) -> (StatusCode, Json<Value>) {
    let name = interaction
        .pointer("/data/name")
        .and_then(Value::as_str)
        .unwrap_or("");
    let guild = interaction
        .get("guild_id")
        .and_then(Value::as_str)
        .unwrap_or("");
    let (user_id, user_name) = username(interaction);
    if guild.is_empty() || user_id.is_empty() {
        return response("Use this command in a server.".into(), true);
    }
    if app.discord_guild_id.is_empty() || guild != app.discord_guild_id {
        return response("This bot is not configured for this server.".into(), true);
    }
    let day = Utc::now().with_timezone(&New_York).date_naive().to_string();
    match name {
        "krillion" => {
            let body = json!({"type":4,"data":{"content":"Krillion daily dive: play the official game, then share your copied result with `/submit-score` to join this community leaderboard.","components":[{"type":1,"components":[{"type":2,"style":5,"label":"Play now!","url":app.activity_url}]}]}});
            (StatusCode::OK, Json(body))
        }
        "submit-score" => {
            let Some(raw) = interaction
                .pointer("/data/options/0/value")
                .and_then(Value::as_str)
            else {
                return response(
                    "Use `/submit-score` with the complete three-line result.".into(),
                    true,
                );
            };
            let avatar = interaction
                .pointer("/member/user/avatar")
                .or_else(|| interaction.pointer("/user/avatar"))
                .and_then(Value::as_str);
            let channel = interaction.get("channel_id").and_then(Value::as_str);
            match submit_score(app, guild, &user_id, &user_name, raw, avatar, channel, true).await {
                Ok(message) => {
                    if let Some(channel) = channel.filter(|_| !app.discord_bot_token.is_empty()) {
                        let app = app.clone();
                        let channel = channel.to_owned();
                        let guild = guild.to_owned();
                        let user_id = user_id.clone();
                        let day = day.clone();
                        tokio::spawn(async move {
                            let client = reqwest::Client::new();
                            let result = async {
                                let rows = app.storage.score_cards(&guild, &day).await?;
                                let entry = rows
                                    .iter()
                                    .find(|row| row.user_id == user_id)
                                    .ok_or_else(|| anyhow::anyhow!("submitted score missing"))?;
                                let png = cards::personal_png(&client, entry).await?;
                                cards::post_png(
                                    &app,
                                    &client,
                                    &channel,
                                    "Your Krillion result card",
                                    png,
                                    None,
                                )
                                .await
                            }
                            .await;
                            if let Err(error) = result {
                                eprintln!("personal score card failed: {error}");
                            }
                        });
                    }
                    response(message, false)
                }
                Err(error) => response(error, true),
            }
        }
        "leaderboard" => match app.storage.shared_leaderboard(guild, &day).await {
            Ok(entries) if entries.is_empty() => response(
                format!(
                    "No scores submitted for {day} yet. Use `/krillion` to play, then `/submit-score` with the copied result."
                ),
                false,
            ),
            Ok(entries) => {
                let lines = entries
                    .iter()
                    .enumerate()
                    .take(30)
                    .map(|(_, e)| format!("{}. **{}** - {} pts", e.rank, e.username, e.score))
                    .collect::<Vec<_>>()
                    .join("\n");
                response(
                    format!(
                        "**Krillion community leaderboard - {day}**\n{lines}\n\nPlayer-reported scores; not verified by Krillion."
                    ),
                    false,
                )
            }
            Err(error) => {
                eprintln!("leaderboard failed: {error}");
                response("Could not load today's leaderboard.".into(), true)
            }
        },
        "history" => match app.storage.shared_history(guild, &user_id, 30).await {
            Ok(rows) if rows.is_empty() => response(
                "No submitted score history yet. Use `/submit-score` after your daily dive.".into(),
                true,
            ),
            Ok(rows) => {
                let lines = rows
                    .iter()
                    .map(|e| format!("{} - #{} - {} pts", e.local_date, e.puzzle_number, e.score))
                    .collect::<Vec<_>>()
                    .join("\n");
                response(
                    format!("**Your recent player-reported scores**\n{lines}"),
                    true,
                )
            }
            Err(error) => {
                eprintln!("history failed: {error}");
                response("Could not load your score history.".into(), true)
            }
        },
        _ => response("Unknown command.".into(), true),
    }
}

pub(super) async fn interaction(
    State(app): State<App>,
    headers: HeaderMap,
    body: Bytes,
) -> (StatusCode, Json<Value>) {
    if !verify(&headers, &body, &app.discord_public_key) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"invalid signature"})),
        );
    }
    let Ok(payload) = serde_json::from_slice::<Value>(&body) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"invalid JSON"})),
        );
    };
    match payload.get("type").and_then(Value::as_i64) {
        Some(1) => (StatusCode::OK, Json(json!({"type":1}))),
        Some(2) => run_command(&app, &payload).await,
        _ => (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"unsupported interaction"})),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::Auth;
    use krillion_storage::Storage;
    use std::sync::Arc;
    #[test]
    fn parses_hex_strictly() {
        assert_eq!(decode_hex::<2>("aabb"), Some([0xaa, 0xbb]));
        assert_eq!(decode_hex::<2>("abc"), None);
    }
    #[test]
    fn reads_discord_member_name() {
        let v = json!({"member":{"nick":"Diver","user":{"id":"123","username":"raw"}}});
        assert_eq!(username(&v), ("123".into(), "Diver".into()));
    }

    #[test]
    fn group_streak_stops_at_first_missed_day() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
        let days = ["2026-12-20", "2026-12-19", "2026-12-17"].map(str::to_owned);
        assert_eq!(streak_length(&days, today), 2);
        let yesterday = today - Duration::days(1);
        assert_eq!(streak_length(&days, yesterday), 1);
    }

    #[tokio::test]
    async fn first_daily_submission_includes_yesterday_and_player_count() {
        let app = App {
            storage: Storage::connect("sqlite::memory:").await.unwrap(),
            auth: Arc::new(Auth::Dev),
            discord_public_key: String::new(),
            activity_url: String::new(),
            discord_guild_id: "guild".into(),
            discord_bot_token: String::new(),
        };
        let raw = "Krillion #158 🦐\n195\n🫧🐟🐟⬛🫧🏮🐟";
        let score = krillion_domain::parse_shared_score(raw).unwrap();
        let yesterday =
            (Utc::now().with_timezone(&New_York).date_naive() - Duration::days(1)).to_string();
        app.storage
            .save_shared_score("guild", "old", "Yesterday", &yesterday, &score, None, 1)
            .await
            .unwrap();
        let first = submit_score(
            &app,
            "guild",
            "a",
            "Alice",
            raw,
            None,
            Some("channel"),
            true,
        )
        .await
        .unwrap();
        assert!(first.contains("Your group is on a 2 day streak!"));
        assert!(first.contains("Here are yesterday's results:"));
        assert!(first.contains("Alice is playing today."));
        let second = submit_score(&app, "guild", "b", "Bob", raw, None, Some("channel"), false)
            .await
            .unwrap();
        assert!(second.contains("Alice and 1 other are playing today."));
        assert!(!second.contains("Here are yesterday's results:"));
    }
}
