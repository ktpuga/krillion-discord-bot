# Retained independent trivia API

[OpenAPI 3.1 contract](openapi.yaml) • [Puzzle authoring](../content/README.md)

This documents the earlier independent trivia game API, which is retained in the Rust workspace but is not used by the Krillion bot flow. The React Activity frontend has been removed. The server handles the Discord bot's `/interactions` endpoint separately.

## Authentication

Request `identify` and `guilds.members.read` with the Embedded App SDK. Exchange the returned code once with `POST /api/auth/discord`. Send only `{"code":"…"}`. The server exchanges the code with Discord, reads the account through `/users/@me`, then checks `/users/@me/guilds/{DISCORD_GUILD_ID}/member` with the same access token. Pending members and nonmembers cannot sign in. Membership is checked at sign-in, so a player who leaves may retain access until the current 30-minute session expires. The check verifies membership, not which channel launched the Activity.

Use the returned `accessToken` for the SDK's authenticate command and `sessionToken` as `Authorization: Bearer <sessionToken>` for game requests. Keep both in memory. The backend stores only the hash of the app session token. A 401 requires a fresh login. No bot token is needed. See Discord's [Activity OAuth guide](https://docs.discord.com/developers/activities/building-an-activity) and [current user and guild membership endpoints](https://docs.discord.com/developers/resources/user).

For local testing only, `APP_ENV=development`, `DEV_AUTH=true` and a loopback `BIND_ADDR` enable `POST /api/auth/dev` with `{"name":"Local diver"}`. In this mode Discord login is disabled. The same trimmed name identifies the same local user. Never expose this mode through a proxy or tunnel. Use a separate database for local testing.

## Game flow

All successes return JSON with HTTP 200. Send `Content-Type: application/json` on JSON requests. The JSON limit is 8 KiB. Timestamps are Unix milliseconds in UTC. Daily selection changes at midnight in America/New_York, including daylight-saving transitions.

1. `GET /api/daily` returns today's date, puzzle ID, round settings, server time and the signed-in player's attempt if one exists. Missing content returns 503 with `DAILY_UNAVAILABLE`.
2. `POST /api/attempts` without a body creates or resumes the one attempt for this player and puzzle. A fresh attempt is `ready`, with no active timer or revealed prompt.
3. `POST /api/attempts/{id}/rounds/next` with `{"index":0}` reveals round zero and starts its 25-second clock. Pass the current result count as the expected index, from 0 through 6. Repeating a previous index returns the current state without advancing another round.
4. `POST /api/attempts/{id}/rounds/{index}/answer` accepts `{"answer":"text"}` up to 200 Unicode characters, or `{"answer":null}` to skip. An empty string is an invalid guess. The first accepted submission resolves that round permanently. An answer at or beyond the deadline times out. Malformed requests do not consume the round.
5. `GET /api/attempts/{id}` reconciles the timer and results after a disconnect or local countdown expiry. Other players' IDs return 404. Attempts remain bound to their original puzzle across midnight. The daily endpoints select the new date.
6. Continue from `ready` until `completed`. `GET /api/leaderboard/daily` lists completed attempts in descending score order. Equal scores share a rank. Completion time and attempt ID stabilize the order within each tie.

Scoring uses NFKC normalization, lowercase, trimming, and whitespace collapse. Punctuation and accents remain significant unless a puzzle defines an alias. The matched result gives only its canonical answer and editorial tier. Future prompts, other players' answers and the full answer banks are never returned. Points are 10, 15, 30, 60, 85 and 100 in ascending tier order. Skips, misses and timeouts score zero. Depth is ten metres per point.

Errors use `{"error":{"code":"ROUND_CONFLICT","message":"…"}}`. Refresh the attempt on 409. A 403 means guild access was denied. A 502 indicates an upstream Discord error. `GET /api/health` is a public process check and does not verify a puzzle is published.

For deployment, see [Discord setup](discord-setup.md).
