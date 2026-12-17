# Authoring daily dives

`launch-week/` contains seven dated prototype puzzles (49 prompts). Dates are examples, not an automatically repeating schedule. Publish new copies for your actual launch dates with the content CLI. Never silently reuse yesterday's puzzle.

Each answer has a canonical label, explicit accepted aliases, and one editorial tier: `plankton` (10), `clever` (15), `schooler` (30), `rare` (60), `deep` (85), `krillion` (100). Ratings estimate recall difficulty; they are **not** measured submission frequency. They freeze at publication. A small answer set need not use every tier.

Choose finite categories with clear qualifiers. Include every member of the stated category, not a handful of examples. Include common spelling variants and singular/plural forms where appropriate. Check aliases after NFKC normalization, lowercase, trim, and collapsed whitespace. Punctuation is significant unless an alias explicitly permits it. Do not add fuzzy matching that can incorrectly accept a different answer.

Review sources and category boundaries in `sources.md`. Initial content is a bounded prototype pack; playtest the editorial difficulty ratings with your server before publication. No original Krillion assets, live APIs, or sampled answer sheets are required.

## Commands

```powershell
cargo run -p krillion-content -- validate content/launch-week
cargo run -p krillion-content -- schedule --start-date 2027-01-01 --output content/scheduled content/launch-week
cargo run -p krillion-content -- import --database-url sqlite://data/dive.db content/scheduled
```

Create the database's parent directory before import. The scheduler writes new files and IDs; it refuses to overwrite files. Import checks schema, dates, IDs, round counts, aliases, and immutable content. It does not prove factual completeness, which remains an editorial responsibility.

Before launch: review each prompt's boundaries and answer coverage, confirm seven consecutive dates in America/New_York, validate, import, and complete a test dive using a separate development database. Add a fresh pack before the current week's dates run out. Answer files must stay on the server and out of the frontend's `public` directory.
