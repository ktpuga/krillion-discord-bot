CREATE TABLE shared_scores (
    guild_id TEXT NOT NULL,
    user_id TEXT NOT NULL,
    username TEXT NOT NULL,
    local_date TEXT NOT NULL,
    puzzle_number INTEGER NOT NULL CHECK (puzzle_number > 0),
    score INTEGER NOT NULL CHECK (score BETWEEN 0 AND 700),
    tiers_json TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (guild_id, user_id, local_date)
);

CREATE INDEX shared_scores_daily_rank ON shared_scores(guild_id, local_date, score DESC, updated_at);
