CREATE TABLE users (
    id TEXT PRIMARY KEY NOT NULL,
    discord_id TEXT UNIQUE NOT NULL,
    name TEXT NOT NULL
);

CREATE TABLE sessions (
    token_hash TEXT PRIMARY KEY NOT NULL,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    expires_at INTEGER NOT NULL
);

CREATE TABLE puzzles (
    id TEXT PRIMARY KEY NOT NULL,
    date TEXT UNIQUE NOT NULL,
    content_json TEXT NOT NULL,
    content_hash TEXT NOT NULL
);

CREATE TRIGGER puzzles_prevent_update BEFORE UPDATE ON puzzles
BEGIN
    SELECT RAISE(ABORT, 'puzzles are immutable');
END;

CREATE TRIGGER puzzles_prevent_delete BEFORE DELETE ON puzzles
BEGIN
    SELECT RAISE(ABORT, 'puzzles are immutable');
END;

CREATE TABLE attempts (
    id TEXT PRIMARY KEY NOT NULL,
    user_id TEXT NOT NULL REFERENCES users(id),
    puzzle_id TEXT NOT NULL REFERENCES puzzles(id),
    score INTEGER NOT NULL DEFAULT 0 CHECK (score BETWEEN 0 AND 700),
    completed_at INTEGER,
    UNIQUE (user_id, puzzle_id)
);

CREATE INDEX attempts_leaderboard
    ON attempts (puzzle_id, score DESC, completed_at, id)
    WHERE completed_at IS NOT NULL;

CREATE TABLE rounds (
    attempt_id TEXT NOT NULL REFERENCES attempts(id),
    round_index INTEGER NOT NULL CHECK (round_index BETWEEN 0 AND 6),
    started_at INTEGER NOT NULL,
    deadline INTEGER NOT NULL CHECK (deadline = started_at + 25000),
    resolved_at INTEGER,
    outcome TEXT CHECK (outcome IN ('matched', 'invalid', 'skipped', 'timeout')),
    answer TEXT,
    canonical TEXT,
    tier TEXT CHECK (tier IN ('plankton', 'clever', 'schooler', 'rare', 'deep', 'krillion')),
    points INTEGER NOT NULL DEFAULT 0 CHECK (points IN (0, 10, 15, 30, 60, 85, 100)),
    PRIMARY KEY (attempt_id, round_index),
    CHECK ((outcome IS NULL) = (resolved_at IS NULL)),
    CHECK ((canonical IS NOT NULL) = (outcome IS 'matched')),
    CHECK ((tier IS NOT NULL) = (outcome IS 'matched')),
    CHECK ((points > 0) = (outcome IS 'matched'))
);

CREATE UNIQUE INDEX rounds_one_active ON rounds (attempt_id) WHERE resolved_at IS NULL;
