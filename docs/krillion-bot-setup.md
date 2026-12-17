# Krillion score bot prototype

This prototype puts an official Krillion launch button and a player-reported daily leaderboard in Discord. It does not read Krillion's private app data. After playing, a user runs `/submit-score`, pastes Krillion's three-line Copy result into the multiline modal, and submits it. The bot checks the puzzle number, seven tier emoji names, and that their point values add to the displayed score. That check can catch mistakes, but it cannot prove the result came from Krillion.

Scores are saved once per Discord user, server, and New York calendar day. A later submission replaces that user's score for the day. `/leaderboard` shows today's results; `/history` shows that user's recent submissions. The day changes at midnight America/New_York.

## Configure Discord

1. In the Discord Developer Portal, create or use your app. Under **General Information**, copy its **Application ID** and **Public Key**. Under **Bot**, reset/copy the bot token. Keep the token secret.
2. Add the application to your private server with the `applications.commands` scope. The bot does not need Gateway intents or message content access.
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

The current server also serves the independent game and still requires the Discord OAuth client ID and secret when `DEV_AUTH=false`. Keep the SQLite file on persistent storage. Put a trusted HTTPS reverse proxy in front of the service and forward `/interactions` to port 3000. Do not expose the development-login configuration through a tunnel.

For local compilation, run `cargo run -p krillion-server` from the project root with the environment configured. Discord cannot reach a loopback-only development service; register and test commands only after the interaction endpoint has a public HTTPS address.

## Register the slash commands

In PowerShell, set `DISCORD_APP_ID`, `DISCORD_BOT_TOKEN`, and `DISCORD_GUILD_ID` in the terminal, then run:

```powershell
node scripts/register-krillion-commands.mjs
```

The script creates or updates `/krillion`, `/submit-score`, `/leaderboard`, and `/history` for that server. It uses per-command POST requests so it leaves any other existing commands in place, and removes the old `/wordle` command from this app if it is still registered.

`/krillion` shows the Play now button. `/submit-score` opens a multiline form for the complete Copy result, including the `Krillion #... :shrimp:` line, score, and seven emoji. Submitting posts the score and current rank to the channel immediately. `/leaderboard` posts today's standings in the channel where it is used. `/history` is visible only to the requesting player.

The current ranking orders scores high to low; this matches Krillion's point totals. Ties share a rank in stored results. Reports are not authenticated by Krillion and can be falsified by editing the pasted text. Do not describe these standings as verified Krillion scores.
