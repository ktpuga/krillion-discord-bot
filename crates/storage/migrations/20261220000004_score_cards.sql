ALTER TABLE shared_scores ADD COLUMN avatar_hash TEXT;
ALTER TABLE shared_scores ADD COLUMN symbols_json TEXT;

CREATE TABLE score_day_posts (
    guild_id TEXT NOT NULL,
    local_date TEXT NOT NULL,
    channel_id TEXT NOT NULL,
    posted_at INTEGER,
    PRIMARY KEY (guild_id, local_date)
);
