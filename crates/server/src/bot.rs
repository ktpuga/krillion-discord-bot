use axum::{
    Json,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use chrono::Utc;
use chrono_tz::America::New_York;
use ring::signature::{ED25519, UnparsedPublicKey};
use serde_json::{Value, json};

use super::App;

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

fn score_modal() -> (StatusCode, Json<Value>) {
    (
        StatusCode::OK,
        Json(
            json!({"type":9,"data":{"custom_id":"submit-score","title":"Submit Krillion result","components":[{"type":1,"components":[{"type":4,"custom_id":"result","label":"Paste all three lines from Copy result","style":2,"required":true,"max_length":500,"placeholder":"Krillion #155 :shrimp: / 415 / seven tier emojis"}]}]}}),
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

fn modal_input(interaction: &Value, custom_id: &str) -> Option<String> {
    for row in interaction.get("data")?.get("components")?.as_array()? {
        for component in row.get("components")?.as_array()? {
            if component.get("custom_id").and_then(Value::as_str) == Some(custom_id) {
                return component.get("value")?.as_str().map(str::to_owned);
            }
        }
    }
    None
}

async fn run_command(app: &App, interaction: &Value) -> (StatusCode, Json<Value>) {
    let is_modal = interaction.get("type").and_then(Value::as_i64) == Some(5);
    let name = if is_modal {
        interaction.pointer("/data/custom_id")
    } else {
        interaction.pointer("/data/name")
    }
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
            if !is_modal {
                return score_modal();
            }
            let Some(raw) = modal_input(interaction, "result") else {
                return response("The result field was empty. Run `/submit-score` and paste the complete copied result.".into(), true);
            };
            let score = match krillion_domain::parse_shared_score(&raw) {
                Ok(score) => score,
                Err(error) => {
                    return response(
                        format!(
                            "Could not validate that result: {error} Scores are player-reported; matching emojis only check the total."
                        ),
                        true,
                    );
                }
            };
            if let Err(error) = app
                .storage
                .save_shared_score(
                    guild,
                    &user_id,
                    &user_name,
                    &day,
                    &score,
                    Utc::now().timestamp_millis(),
                )
                .await
            {
                eprintln!("score save failed: {error}");
                return response("Could not save that score right now.".into(), true);
            }
            match app.storage.shared_leaderboard(guild, &day).await {
                Ok(entries) => {
                    let rank = entries
                        .iter()
                        .find(|entry| entry.user_id == user_id)
                        .map(|entry| entry.rank)
                        .unwrap_or(0);
                    response(
                        format!(
                            "**{}** submitted **{} points** for Krillion #{} - rank **{}** today. Player-reported; not verified by Krillion. Run `/leaderboard` for the standings.",
                            user_name, score.score, score.puzzle_number, rank
                        ),
                        false,
                    )
                }
                Err(error) => {
                    eprintln!("leaderboard refresh failed: {error}");
                    response(
                        format!(
                            "Score saved: **{} points** for Krillion #{}. Player-reported; not verified by Krillion.",
                            score.score, score.puzzle_number
                        ),
                        false,
                    )
                }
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
        Some(2) | Some(5) => run_command(&app, &payload).await,
        _ => (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"unsupported interaction"})),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_hex_strictly() {
        assert_eq!(decode_hex::<2>("aabb"), Some([0xaa, 0xbb]));
        assert_eq!(decode_hex::<2>("abc"), None);
    }
    #[test]
    fn reads_discord_member_name_and_modal_input() {
        let v = json!({"member":{"nick":"Diver","user":{"id":"123","username":"raw"}},"data":{"components":[{"components":[{"custom_id":"result","value":"raw result"}]}]}});
        assert_eq!(username(&v), ("123".into(), "Diver".into()));
        assert_eq!(modal_input(&v, "result").as_deref(), Some("raw result"));
    }
}
