use std::time::Duration;

use anyhow::{Context, Result};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use chrono::{Duration as Days, NaiveDate, Utc};
use chrono_tz::America::New_York;
use krillion_domain::Tier;
use krillion_storage::ScoreCardEntry;
use reqwest::{Client, multipart};
use serde_json::json;

use super::{App, bot};

const WIDTH: u32 = 1100;
const PER_PAGE: usize = 12;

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
    let mut svg = start_svg(365);
    svg.push_str(&format!(
        r##"<text x="50" y="64" font-size="28" font-weight="bold">KRILLION #{}</text>
<text x="50" y="94" font-size="16" class="muted">DAILY RESULT</text>"##,
        entry.puzzle_number
    ));
    let avatar = avatar(client, &entry.user_id, entry.avatar_hash.as_deref()).await;
    draw_card(&mut svg, entry, 390, 50, avatar.as_deref());
    svg.push_str(r##"<text x="50" y="315" font-size="15" class="muted">Player-reported · not verified by Krillion</text></svg>"##);
    png(&svg, 365)
}

pub(super) async fn final_png(
    client: &Client,
    day: &str,
    rows: &[ScoreCardEntry],
    total_players: usize,
    streak: usize,
    page: usize,
    pages: usize,
) -> Result<Vec<u8>> {
    let height = 210 + (rows.len().div_ceil(3) as u32) * 270;
    let mut svg = start_svg(height);
    let puzzle = rows.first().map_or(0, |row| row.puzzle_number);
    svg.push_str(&format!(r##"<text x="50" y="62" font-size="30" font-weight="bold">KRILLION #{puzzle} · FINAL RESULTS</text>
<text x="50" y="97" font-size="17" class="muted">{} · GROUP STREAK: {} DAYS 🔥🔥🔥</text>
<text x="50" y="129" font-size="17" class="muted">{} players played today · page {page}/{pages}</text>"##,
        xml(day), streak, total_players));
    for (index, row) in rows.iter().enumerate() {
        let x = 50 + (index % 3) as u32 * 350;
        let y = 162 + (index / 3) as u32 * 270;
        let avatar = avatar(client, &row.user_id, row.avatar_hash.as_deref()).await;
        draw_card(&mut svg, row, x, y, avatar.as_deref());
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
    let mut payload = json!({"content":caption,"allowed_mentions":{"parse":[]}});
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
        if let Err(error) = post_yesterday(&app, &client).await {
            eprintln!("daily score card failed: {error}");
        }
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
}

async fn post_yesterday(app: &App, client: &Client) -> Result<()> {
    let yesterday = (Utc::now().with_timezone(&New_York).date_naive() - Days::days(1)).to_string();
    let Some(channel) = app
        .storage
        .claim_final_card(&app.discord_guild_id, &yesterday)
        .await?
    else {
        return Ok(());
    };
    let result = publish_day(app, client, &channel, &yesterday).await;
    app.storage
        .finish_final_card(
            &app.discord_guild_id,
            &yesterday,
            result.as_ref().ok().map(|_| Utc::now().timestamp_millis()),
        )
        .await?;
    result
}

async fn publish_day(app: &App, client: &Client, channel: &str, day: &str) -> Result<()> {
    let rows = app.storage.score_cards(&app.discord_guild_id, day).await?;
    if rows.is_empty() {
        return Ok(());
    }
    let date = NaiveDate::parse_from_str(day, "%Y-%m-%d")?;
    let streak = bot::streak_length(&app.storage.shared_days(&app.discord_guild_id).await?, date);
    let pages = rows.len().div_ceil(PER_PAGE);
    for (index, chunk) in rows.chunks(PER_PAGE).enumerate() {
        let bytes = final_png(client, day, chunk, rows.len(), streak, index + 1, pages).await?;
        let caption = format!(
            "Krillion #{} final results for {day}: {} players played today. Group streak: {streak} days. Page {}/{}.",
            rows[0].puzzle_number,
            rows.len(),
            index + 1,
            pages
        );
        post_png(app, client, channel, &caption, bytes, None).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let mut svg = start_svg(365);
        draw_card(&mut svg, &entry, 390, 50, None);
        svg.push_str("</svg>");
        assert!(svg.contains("Alice &amp; Bob"));
        let bytes = png(&svg, 365).unwrap();
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(bytes.len() > 1_000);
    }
}
