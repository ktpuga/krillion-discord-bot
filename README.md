# Krillion Discord score bot

This Rust service adds a bot workflow around Krillion's existing Discord Activity. `/krillion` posts a button that opens the official game. After playing, users can paste Krillion's Copy result with `/submit-score`; the bot records a daily score and updates the channel leaderboard.

The project does not recreate Krillion's Activity or access its private data. Submitted results are player-reported. The bot checks that the seven rarity emoji symbols add up to the pasted score, but that does not authenticate the result.

## Commands

- `/krillion` - show the official Krillion Activity launch button.
- `/submit-score` - open a multiline form for the three-line Copy result and post the submitted score and rank.
- `/leaderboard` - show today's standings in the current channel.
- `/history` - show your recent submissions privately.

Scores are stored per Discord user and server by America/New_York calendar date. A new submission replaces that user's score for the day. The local-time daily standings reset at midnight Eastern.

## Setup

Follow [the bot setup guide](docs/krillion-bot-setup.md) to configure the Discord application, expose the signed interactions endpoint over HTTPS, and register the commands. Set `KRILLION_ACTIVITY_URL` to the Krillion Activity URL you already tested.

For local compilation, install stable Rust and run:

```powershell
cargo check -p krillion-server --offline
cargo run -p krillion-server
```

The server stores submitted scores in SQLite and does not depend on the earlier content importer.

## Verification

```powershell
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

Database-backed SQLite tests are temporarily removed. They should be added back before relying on automated coverage for score persistence, leaderboards, and restart behavior.

Keep Discord tokens and OAuth secrets in environment variables. Store the SQLite database on persistent storage and restrict access to it and its backups.
