# Krillion score bot prototype

This prototype puts an official Krillion launch button and a player-reported daily leaderboard in Discord. It does not read Krillion's private app data. After playing, a user can run `/submit-score result:<copied result>` or post the three-line Copy result directly in a server channel. The bot checks the puzzle number, seven tier symbols, and that their point values add to the displayed score. That check can catch mistakes, but it cannot prove the result came from Krillion.

Scores are saved once per Discord user, server, and New York calendar day. A later submission replaces that user's score for the day. `/leaderboard` shows today's results; `/history` shows that user's recent submissions. The day changes at midnight America/New_York.

## Configure Discord

1. In the Discord Developer Portal, create or use your app. Under **General Information**, copy its **Application ID** and **Public Key**. Under **Bot**, reset/copy the bot token. Keep the token secret.
2. Add the application to your private server with the `applications.commands` and `bot` scopes. Enable Message Content Intent for ordinary result posts, and give the bot permission to view channels and send messages and attachments.
3. Set the Interactions Endpoint URL to `https://YOUR_HOST/interactions`. The Rust service responds to Discord's ping and verifies each signed interaction.
4. Copy your server ID with Developer Mode enabled. Use the same application ID for `DISCORD_APP_ID` and `DISCORD_CLIENT_ID`.

## Run the bot service

Set these environment variables on the host:

```text
APP_ENV=production
DEV_AUTH=false
BIND_ADDR=0.0.0.0:3000
DATABASE_URL=sqlite:///data/krillion.db
DISCORD_APP_ID=your-application-id
DISCORD_BOT_TOKEN=your-bot-token
DISCORD_PUBLIC_KEY=your-public-key
DISCORD_GUILD_ID=your-server-id
DISCORD_CLIENT_ID=your-application-id
DISCORD_CLIENT_SECRET=your-discord-oauth-client-secret
KRILLION_ACTIVITY_URL=https://discord.com/activities/your-krillion-activity-id
```

The current server also serves the independent game and still requires the Discord OAuth client ID and secret when `DEV_AUTH=false`. Keep the SQLite file on persistent storage. Put a trusted HTTPS reverse proxy in front of the service and forward `/interactions` to port 3000. Do not expose the development-login configuration through a tunnel. The bot token is also used by the long-running Gateway connection for ordinary channel messages. In the Discord Developer Portal, enable **Message Content Intent** under Bot → Privileged Gateway Intents. Install the bot with permission to view channels, read message history, and send messages. The bot reads Krillion results only in the configured `DISCORD_GUILD_ID` and ignores messages from other bots.

For local compilation, run `cargo run -p krillion-server` from the project root with the environment configured. Discord cannot reach a loopback-only development service; register and test commands only after the interaction endpoint has a public HTTPS address.

## Register the slash commands

In PowerShell, set `DISCORD_APP_ID`, `DISCORD_BOT_TOKEN`, and `DISCORD_GUILD_ID` in the terminal, then run:

```powershell
node scripts/register-krillion-commands.mjs
```

The script creates or updates `/krillion`, `/submit-score`, `/leaderboard`, and `/history` for that server. It uses per-command POST requests so it leaves any other existing commands in place, and removes the old `/wordle` command from this app if it is still registered.

`/krillion` shows the Play now button. `/submit-score` takes a required `result` text argument containing the complete Copy result, including the `Krillion #... 🦐` line, score, and seven emoji (a `⬛` slot counts as zero points). The bot posts the result, score, and rank publicly, followed by a personal PNG card. Alternatively, post the complete result as an ordinary channel message; the bot replies with the score, rank, and personal card while leaving the original message visible. `/leaderboard` posts today's standings in the channel where it is used. `/history` is visible only to the requesting player. The first submission on each New York calendar day also shows the group's consecutive-day streak and yesterday's top ten results, when available. Each confirmation names the first submitter and how many others have joined today.

After midnight New York time, the bot posts final leaderboard PNGs in the channel where that day's first score was submitted. It checks every minute and posts only when the day has at least one score. Large groups are split across images with 12 players per page; the footer counts everyone as “N players played today.” Discord avatar images are fetched from Discord's CDN; when unavailable, a colored placeholder is used. The image and replay state is kept in SQLite so restarts do not normally post the same daily summary twice. If sending a page fails, the bot retries on the next check.

For emoji parsing, the bot accepts both rendered emoji and Discord's text forms such as `:bubbles:`, `:hook:`, and `:star2:`. Black squares score zero; other reactions or commentary are ignored when counting the seven mapped result symbols. It still rejects a score when those seven symbols do not add up to the stated total. A historical result that lists 465 points with five `:izakaya_lantern:`, one `:fish:`, and one `:black_medium_square:` adds up to 455 and is rejected as inconsistent.

The current ranking orders scores high to low; this matches Krillion's point totals. Ties share a rank in stored results. Reports are not authenticated by Krillion and can be falsified by editing the pasted text. Do not describe these standings as verified Krillion scores.
