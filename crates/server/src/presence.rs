use std::{collections::BTreeMap, env};

use reqwest::Client;
use serde_json::Value;

use super::{App, cards};

// Presence events describe a visible Activity, not the player's board or score.
pub(super) struct PresenceTracker {
    app_id: String,
    channel_id: String,
    players: BTreeMap<String, cards::PlayingUser>,
}

impl PresenceTracker {
    pub(super) fn from_env() -> Self {
        Self {
            app_id: env::var("KRILLION_PRESENCE_APP_ID").unwrap_or_default(),
            channel_id: env::var("KRILLION_PLAYING_CHANNEL_ID").unwrap_or_default(),
            players: BTreeMap::new(),
        }
    }

    pub(super) fn intent(&self) -> u32 {
        if self.app_id.is_empty() || self.channel_id.is_empty() {
            0
        } else {
            1 << 8
        }
    }

    pub(super) fn clear(&mut self) {
        self.players.clear();
    }

    pub(super) async fn handle(&mut self, app: &App, http: &Client, event: &Value) {
        if self.intent() == 0 || event["guild_id"].as_str() != Some(&app.discord_guild_id) {
            return;
        }
        let Some(id) = event["user"]["id"].as_str() else {
            return;
        };
        if event["user"]["bot"] == true {
            return;
        }
        let playing = shows_activity(event, &self.app_id);
        let changed = if playing {
            let name = event["member"]["nick"]
                .as_str()
                .or_else(|| event["user"]["global_name"].as_str())
                .or_else(|| event["user"]["username"].as_str())
                .unwrap_or("Player");
            let user = cards::PlayingUser {
                id: id.to_owned(),
                name: name.to_owned(),
                avatar_hash: event["user"]["avatar"].as_str().map(str::to_owned),
            };
            self.players.insert(id.to_owned(), user).is_none()
        } else {
            self.players.remove(id).is_some()
        };
        if !changed || self.players.is_empty() {
            return;
        }
        let players: Vec<_> = self.players.values().cloned().collect();
        let pages = players.len().div_ceil(cards::PER_PAGE);
        for (index, page) in players.chunks(cards::PER_PAGE).enumerate() {
            match cards::playing_png(http, page, players.len(), index + 1, pages).await {
                Ok(bytes) => {
                    let caption = format!(
                        "{} playing Krillion now · results pending · page {}/{}",
                        players.len(),
                        index + 1,
                        pages
                    );
                    if let Err(error) =
                        cards::post_png(app, http, &self.channel_id, &caption, bytes, None).await
                    {
                        eprintln!("Krillion activity card failed to post: {error}");
                    }
                }
                Err(error) => eprintln!("Krillion activity card failed to render: {error}"),
            }
        }
    }
}

fn shows_activity(event: &Value, app_id: &str) -> bool {
    event["activities"].as_array().is_some_and(|activities| {
        activities
            .iter()
            .any(|activity| activity["application_id"].as_str() == Some(app_id))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn matches_application_id_only() {
        assert!(shows_activity(
            &json!({"activities":[{"application_id":"123","name":"Krillion"}]}),
            "123"
        ));
        assert!(!shows_activity(
            &json!({"activities":[{"application_id":"456","name":"Krillion"}]}),
            "123"
        ));
        assert!(!shows_activity(&json!({"activities":[]}), "123"));
    }
}
