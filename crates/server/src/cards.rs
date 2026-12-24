use std::time::Duration;

use anyhow::{Context, Result};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use chrono::{DateTime, Duration as Days, NaiveDate, TimeZone, Utc};
use chrono_tz::America::New_York;
use krillion_domain::Tier;
use krillion_storage::ScoreCardEntry;
use reqwest::{Client, multipart};
use serde_json::json;

use super::{App, bot};

const WIDTH: u32 = 1100;
pub(super) const PER_PAGE: usize = 12;
const WILLWEIRD_EMOJI: &str = "<:willweird:1557226294796619816>";

fn midnight_after(date: NaiveDate) -> DateTime<Utc> {
    New_York
        .from_local_datetime(
            &(date + Days::days(1))
                .and_hms_opt(0, 0, 0)
                .expect("valid midnight"),
        )
        .single()
        .expect("midnight is unambiguous in New York")
        .with_timezone(&Utc)
}

fn due_day(now: DateTime<Utc>) -> NaiveDate {
    now.with_timezone(&New_York).date_naive() - Days::days(1)
}

fn next_cutoff(now: DateTime<Utc>) -> DateTime<Utc> {
    let day = now.with_timezone(&New_York).date_naive();
    midnight_after(day)
}

#[derive(Clone)]
pub(super) struct PlayingUser {
    pub id: String,
    pub name: String,
    pub avatar_hash: Option<String>,
}

pub(super) async fn playing_png(
    client: &Client,
    players: &[PlayingUser],
    total: usize,
    page: usize,
    pages: usize,
) -> Result<Vec<u8>> {
    let height = 100 + players.len().div_ceil(3) as u32 * 520;
    let mut svg = start_svg(height);
    svg.push_str(&format!(r##"<text x="550" y="52" text-anchor="middle" font-size="28">KRILLION · PLAYING NOW · {total} PLAYERS · PAGE {page}/{pages}</text>"##));
    let avatars = futures_util::future::join_all(
        players
            .iter()
            .map(|player| avatar(client, &player.id, player.avatar_hash.as_deref())),
    )
    .await;
    for (index, (player, avatar_uri)) in players.iter().zip(avatars).enumerate() {
        let x = 50 + (index % 3) as u32 * 350;
        let y = 78 + (index / 3) as u32 * 520;
        let name = xml(&player.name.chars().take(20).collect::<String>());
        svg.push_str(&format!(r##"<rect x="{x}" y="{y}" width="320" height="500" rx="24" fill="#171719" stroke="#414144"/><circle cx="{}" cy="{}" r="78" fill="#475569"/>"##, x + 160, y + 103));
        if let Some(uri) = avatar_uri {
            svg.push_str(&format!(r##"<clipPath id="playing-{index}"><circle cx="{}" cy="{}" r="78"/></clipPath><image href="{uri}" x="{}" y="{}" width="156" height="156" preserveAspectRatio="xMidYMid slice" clip-path="url(#playing-{index})"/>"##, x + 160, y + 103, x + 82, y + 25));
        }
        svg.push_str(&format!(
            r##"<text x="{}" y="{}" text-anchor="middle" font-size="22">{name}</text>"##,
            x + 160,
            y + 220
        ));
        // Unfilled tiles: Discord presence supplies no result grid.
        for row in 0..6 {
            for col in 0..5 {
                let tile_x = x + 40 + col * 49;
                let tile_y = y + 242 + row * 39;
                svg.push_str(&format!(r##"<rect x="{tile_x}" y="{tile_y}" width="39" height="32" fill="#222224" stroke="#4b4b4e"/>"##));
            }
        }
        svg.push_str(&format!(r##"<text x="{}" y="{}" text-anchor="middle" font-size="16" class="muted">IN ACTIVITY</text>"##, x + 160, y + 488));
    }
    svg.push_str("</svg>");
    png(&svg, height)
}

fn xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn symbol(tier: Option<Tier>) -> &'static str {
    match tier {
        None => "⬛",
        Some(Tier::Plankton) => "🫧",
        Some(Tier::Clever) => "🤡",
        Some(Tier::Schooler) => "🐟",
        Some(Tier::Rare) => "🦑",
        Some(Tier::Deep) => "🏮",
        Some(Tier::Krillion) => "🌟",
    }
}

async fn avatar(client: &Client, user_id: &str, hash: Option<&str>) -> Option<String> {
    let url = if let Some(hash) = hash.filter(|hash| hash.bytes().all(|c| c.is_ascii_hexdigit())) {
        if !user_id.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        format!("https://cdn.discordapp.com/avatars/{user_id}/{hash}.png?size=128")
    } else {
        let index = (user_id.parse::<u64>().ok()? >> 22) % 6;
        format!("https://cdn.discordapp.com/embed/avatars/{index}.png")
    };
    let bytes = client
        .get(url)
        .timeout(Duration::from_secs(5))
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?
        .bytes()
        .await
        .ok()?;
    if bytes.len() > 2_000_000 {
        return None;
    }
    Some(format!("data:image/png;base64,{}", STANDARD.encode(bytes)))
}

fn start_svg(height: u32) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{height}" viewBox="0 0 {WIDTH} {height}">
<rect width="100%" height="100%" fill="#111216"/>
<style>text{{font-family:DejaVu Sans,Arial,sans-serif;fill:#f4f4f5}} .muted{{fill:#a1a1aa}} .emoji{{font-family:Noto Color Emoji,Segoe UI Emoji,sans-serif}}</style>
"##
    )
}

fn draw_card(svg: &mut String, entry: &ScoreCardEntry, x: u32, y: u32, avatar_uri: Option<&str>) {
    let name = xml(&entry.username.chars().take(22).collect::<String>());
    svg.push_str(&format!(
        r##"<rect x="{x}" y="{y}" width="320" height="246" rx="18" fill="#1c1e23" stroke="#3b3d43"/>
<circle cx="{}" cy="{}" r="43" fill="#475569"/>"##,
        x + 160,
        y + 66
    ));
    if let Some(uri) = avatar_uri {
        svg.push_str(&format!(r##"<clipPath id="avatar-{}"><circle cx="{}" cy="{}" r="40"/></clipPath><image href="{uri}" x="{}" y="{}" width="80" height="80" preserveAspectRatio="xMidYMid slice" clip-path="url(#avatar-{})"/>"##,
            xml(&entry.user_id), x + 160, y + 66, x + 120, y + 26, xml(&entry.user_id)));
    }
    svg.push_str(&format!(
        r##"<text x="{}" y="{}" text-anchor="middle" font-size="21" font-weight="bold">{name}</text>
<text x="{}" y="{}" text-anchor="middle" font-size="16" class="muted">#{} · {} POINTS</text>"##,
        x + 160,
        y + 136,
        x + 160,
        y + 163,
        entry.rank,
        entry.score
    ));
    for (index, tier) in entry.tiers.iter().take(7).enumerate() {
        let px = x + 42 + index as u32 * 39;
        let glyph = entry
            .symbols
            .get(index)
            .map(String::as_str)
            .unwrap_or_else(|| symbol(*tier));
        svg.push_str(&format!(
            r##"<text x="{px}" y="{}" font-size="28" class="emoji">{}</text>"##,
            y + 211,
            xml(glyph)
        ));
    }
}

fn png(svg: &str, height: u32) -> Result<Vec<u8>> {
    let mut options = resvg::usvg::Options::default();
    options.fontdb_mut().load_system_fonts();
    let tree = resvg::usvg::Tree::from_str(svg, &options).context("invalid score card SVG")?;
    let mut pixmap =
        resvg::tiny_skia::Pixmap::new(WIDTH, height).context("could not allocate score card")?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::default(),
        &mut pixmap.as_mut(),
    );
    pixmap.encode_png().context("could not encode score card")
}

pub(super) async fn personal_png(client: &Client, entry: &ScoreCardEntry) -> Result<Vec<u8>> {
    let mut svg = start_svg(320);
    svg.push_str(&format!(
        r##"<text x="50" y="64" font-size="28" font-weight="bold">KRILLION #{}</text>
<text x="50" y="94" font-size="16" class="muted">DAILY RESULT</text>"##,
        entry.puzzle_number
    ));
    let avatar = avatar(client, &entry.user_id, entry.avatar_hash.as_deref()).await;
    draw_card(&mut svg, entry, 390, 50, avatar.as_deref());
    svg.push_str("</svg>");
    png(&svg, 320)
}

pub(super) async fn final_png(
    client: &Client,
    day: &str,
    rows: &[ScoreCardEntry],
    total_players: usize,
    streak: usize,
    _page: usize,
    _pages: usize,
) -> Result<Vec<u8>> {
    let height = 210 + (rows.len().div_ceil(3) as u32) * 270;
    let mut svg = start_svg(height);
    let puzzle = rows.first().map_or(0, |row| row.puzzle_number);
    svg.push_str(&format!(r##"<text x="50" y="62" font-size="30" font-weight="bold">KRILLION #{puzzle} · FINAL RESULTS</text>
<text x="50" y="97" font-size="17" class="muted">{} · GROUP STREAK: {} DAYS 🔥🔥🔥</text>
<text x="50" y="129" font-size="17" class="muted">{} players played on {}</text>"##,
        xml(day), streak, total_players, xml(day)));
    let avatars = futures_util::future::join_all(
        rows.iter()
            .map(|row| avatar(client, &row.user_id, row.avatar_hash.as_deref())),
    )
    .await;
    for (index, (row, avatar_uri)) in rows.iter().zip(avatars).enumerate() {
        let x = 50 + (index % 3) as u32 * 350;
        let y = 162 + (index / 3) as u32 * 270;
        draw_card(&mut svg, row, x, y, avatar_uri.as_deref());
    }
    svg.push_str("</svg>");
    png(&svg, height)
}

pub(super) fn live_leaderboard_png(
    day: &str,
    rows: &[ScoreCardEntry],
    total: usize,
) -> Result<Vec<u8>> {
    let height = 150 + rows.len().max(1) as u32 * 76;
    let mut svg = start_svg(height);
    svg.push_str(&format!(r##"<text x="50" y="58" font-size="30" font-weight="bold">KRILLION · TODAY'S LEADERBOARD</text>
<text x="50" y="91" font-size="17" class="muted">{} · {} players</text>"##, xml(day), total));
    if rows.is_empty() {
        svg.push_str(r##"<text x="50" y="162" font-size="23">No scores submitted yet. Be the first to play!</text>"##);
    }
    for (index, row) in rows.iter().enumerate() {
        let y = 118 + index as u32 * 76;
        let name = xml(&row.username.chars().take(24).collect::<String>());
        svg.push_str(&format!(
            r##"<rect x="40" y="{y}" width="1020" height="64" rx="12" fill="#1c1e23"/>
<text x="60" y="{}" font-size="21">#{}  {name}</text>
<text x="495" y="{}" font-size="21">{} pts</text>"##,
            y + 42,
            row.rank,
            y + 42,
            row.score
        ));
        for (slot, tier) in row.tiers.iter().take(7).enumerate() {
            let glyph = row
                .symbols
                .get(slot)
                .map(String::as_str)
                .unwrap_or_else(|| symbol(*tier));
            svg.push_str(&format!(
                r##"<text x="{}" y="{}" font-size="27" class="emoji">{}</text>"##,
                675 + slot as u32 * 52,
                y + 43,
                xml(glyph)
            ));
        }
    }
    svg.push_str("</svg>");
    png(&svg, height)
}

pub(super) async fn post_png(
    app: &App,
    client: &Client,
    channel: &str,
    caption: &str,
    bytes: Vec<u8>,
    reply_to: Option<&str>,
) -> Result<()> {
    post_png_with_mentions(app, client, channel, caption, bytes, reply_to, &[]).await
}

pub(super) async fn edit_interaction_response(
    client: &Client,
    application_id: &str,
    interaction_token: &str,
    caption: &str,
    bytes: Vec<u8>,
    activity_url: &str,
) -> Result<()> {
    let payload = json!({
        "content": caption,
        "attachments": [{"id": "0", "filename": "krillion.png"}],
        "allowed_mentions": {"parse": []},
        "components": [{"type":1,"components":[{"type":2,"style":5,"label":"Play now!","url":activity_url}]}]
    });
    let form = multipart::Form::new()
        .text("payload_json", payload.to_string())
        .part(
            "files[0]",
            multipart::Part::bytes(bytes)
                .file_name("krillion.png")
                .mime_str("image/png")?,
        );
    client
        .patch(format!(
            "https://discord.com/api/v10/webhooks/{application_id}/{interaction_token}/messages/@original"
        ))
        .multipart(form)
        .send()
        .await?
        .error_for_status()?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn post_png_with_mentions(
    app: &App,
    client: &Client,
    channel: &str,
    caption: &str,
    bytes: Vec<u8>,
    reply_to: Option<&str>,
    mention_ids: &[String],
) -> Result<()> {
    let allowed_mentions = if mention_ids.is_empty() {
        json!({"parse":[]})
    } else {
        json!({"users":mention_ids})
    };
    let mut payload = json!({"content":caption,"allowed_mentions":allowed_mentions});
    if let Some(message_id) = reply_to {
        payload["message_reference"] = json!({"message_id":message_id,"channel_id":channel,"guild_id":app.discord_guild_id,"fail_if_not_exists":false});
    }
    let form = multipart::Form::new()
        .text("payload_json", payload.to_string())
        .part(
            "files[0]",
            multipart::Part::bytes(bytes)
                .file_name("krillion.png")
                .mime_str("image/png")?,
        );
    client
        .post(format!(
            "https://discord.com/api/v10/channels/{channel}/messages"
        ))
        .header("Authorization", format!("Bot {}", app.discord_bot_token))
        .multipart(form)
        .send()
        .await?
        .error_for_status()?;
    Ok(())
}

pub(super) async fn run_daily(app: App) {
    if let Err(error) = app.storage.recover_pending_final_cards().await {
        eprintln!("could not recover daily card state: {error}");
    }
    let client = Client::new();
    loop {
        let day = due_day(Utc::now()).to_string();
        if let Err(error) = post_day(&app, &client, &day).await {
            eprintln!("daily score card failed: {error}");
        }
        let now = Utc::now();
        let wait = (next_cutoff(now) - now)
            .to_std()
            .unwrap_or(Duration::from_secs(1))
            .min(Duration::from_secs(60));
        tokio::time::sleep(wait).await;
    }
}

async fn post_day(app: &App, client: &Client, day: &str) -> Result<()> {
    let Some(channel) = app
        .storage
        .claim_final_card(&app.discord_guild_id, day)
        .await?
    else {
        return Ok(());
    };
    let result = publish_day(app, client, &channel, day).await;
    app.storage
        .finish_final_card(
            &app.discord_guild_id,
            day,
            result.as_ref().ok().map(|_| Utc::now().timestamp_millis()),
        )
        .await?;
    result
}

fn leaderboard_lines(rows: &[ScoreCardEntry], top_score: i64) -> String {
    let mut lines = String::new();
    let mut current_score = None;
    for row in rows {
        if current_score != Some(row.score) {
            if current_score.is_some() {
                lines.push('\n');
            }
            if row.score == top_score {
                lines.push_str("👑 ");
            }
            lines.push_str(&format!("**{} pts:**", row.score));
            current_score = Some(row.score);
        }
        lines.push_str(&format!(" <@{}>", row.user_id));
    }
    lines
}

async fn publish_day(app: &App, client: &Client, channel: &str, day: &str) -> Result<()> {
    let rows = app.storage.score_cards(&app.discord_guild_id, day).await?;
    if rows.is_empty() {
        return Ok(());
    }
    let date = NaiveDate::parse_from_str(day, "%Y-%m-%d")?;
    let streak = bot::streak_length(&app.storage.shared_days(&app.discord_guild_id).await?, date);
    let pages = rows.len().div_ceil(PER_PAGE);
    let mut images = Vec::new();
    for (index, chunk) in rows.chunks(PER_PAGE).enumerate() {
        let bytes = final_png(client, day, chunk, rows.len(), streak, index + 1, pages).await?;
        images.push(bytes);
    }
    let intro = if date == Utc::now().with_timezone(&New_York).date_naive() - Days::days(1) {
        "Here are yesterday's results"
    } else {
        "Here are the results"
    };
    let caption = format!(
        "Your group is on a {streak} day streak! {}\n{intro} for Krillion #{} ({day}):\n{}",
        WILLWEIRD_EMOJI.repeat(3),
        rows[0].puzzle_number,
        leaderboard_lines(&rows, rows[0].score)
    );
    let mention_ids: Vec<String> = rows.iter().map(|row| row.user_id.clone()).collect();
    for (batch, group) in images.chunks(10).enumerate() {
        let mut form = multipart::Form::new();
        for (index, bytes) in group.iter().enumerate() {
            form = form.part(
                format!("files[{index}]"),
                multipart::Part::bytes(bytes.clone())
                    .file_name(format!("krillion-{}.png", batch * 10 + index + 1))
                    .mime_str("image/png")?,
            );
        }
        let payload = json!({"content":if batch == 0 {caption.as_str()} else {""},
            "allowed_mentions":{"users":if batch == 0 {mention_ids.as_slice()} else {&[]}}});
        client
            .post(format!(
                "https://discord.com/api/v10/channels/{channel}/messages"
            ))
            .header("Authorization", format!("Bot {}", app.discord_bot_token))
            .multipart(form.text("payload_json", payload.to_string()))
            .send()
            .await?
            .error_for_status()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daily_recap_becomes_due_at_midnight_new_york_time() {
        let winter_day = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
        let before_winter = Utc.with_ymd_and_hms(2026, 12, 21, 4, 59, 59).unwrap();
        let at_winter = Utc.with_ymd_and_hms(2026, 12, 21, 5, 0, 0).unwrap();
        assert_eq!(due_day(before_winter), winter_day - Days::days(1));
        assert_eq!(next_cutoff(before_winter), at_winter);
        assert_eq!(due_day(at_winter), winter_day);

        let summer_day = NaiveDate::from_ymd_opt(2026, 6, 20).unwrap();
        let at_summer = Utc.with_ymd_and_hms(2026, 6, 21, 4, 0, 0).unwrap();
        assert_eq!(due_day(at_summer), summer_day);
        assert_eq!(midnight_after(summer_day), at_summer);
    }

    #[test]
    fn leaderboard_groups_ties_and_mentions_every_player() {
        let row = |id: &str, score: i64| ScoreCardEntry {
            rank: 1,
            user_id: id.to_owned(),
            username: id.to_owned(),
            score,
            puzzle_number: 158,
            tiers: vec![],
            symbols: vec![],
            avatar_hash: None,
        };
        let rows = [row("1", 500), row("2", 450), row("3", 450)];
        assert_eq!(
            leaderboard_lines(&rows, 500),
            "👑 **500 pts:** <@1>\n**450 pts:** <@2> <@3>"
        );
    }

    #[tokio::test]
    async fn presence_image_includes_more_than_three_players() {
        let players = (0..4)
            .map(|index| PlayingUser {
                id: format!("invalid-{index}"),
                name: format!("Player {index}"),
                avatar_hash: None,
            })
            .collect::<Vec<_>>();
        let bytes = playing_png(&Client::new(), &players, 4, 1, 1)
            .await
            .unwrap();
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert_eq!(u32::from_be_bytes(bytes[20..24].try_into().unwrap()), 1140);
    }

    #[test]
    fn card_png_contains_real_pixels_and_symbols() {
        let entry = ScoreCardEntry {
            rank: 1,
            user_id: "123".into(),
            username: "Alice & Bob".into(),
            score: 195,
            puzzle_number: 158,
            tiers: vec![
                Some(Tier::Plankton),
                Some(Tier::Schooler),
                Some(Tier::Schooler),
                None,
                Some(Tier::Plankton),
                Some(Tier::Deep),
                Some(Tier::Schooler),
            ],
            symbols: vec!["🫧", "🐟", "🐟", "⬛", "🫧", "🏮", "🐟"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            avatar_hash: None,
        };
        let mut svg = start_svg(320);
        draw_card(&mut svg, &entry, 390, 50, None);
        svg.push_str("</svg>");
        assert!(svg.contains("Alice &amp; Bob"));
        let bytes = png(&svg, 320).unwrap();
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(bytes.len() > 1_000);
    }
}
