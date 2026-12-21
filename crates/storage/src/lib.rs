mod attempts;
mod models;
mod shared_scores;
#[cfg(test)]
mod tests;

pub use models::*;
pub use shared_scores::ScoreCardEntry;
pub use shared_scores::SharedScoreEntry;

use std::{str::FromStr, time::Duration};

use krillion_domain::Puzzle;
use sha2::{Digest, Sha256};
use sqlx::{
    SqliteConnection, SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};
use thiserror::Error;
use uuid::Uuid;

pub type Result<T> = std::result::Result<T, StorageError>;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("database operation failed")]
    Database(#[from] sqlx::Error),
    #[error("database migration failed")]
    Migration(#[from] sqlx::migrate::MigrateError),
    #[error("invalid puzzle: {0}")]
    InvalidPuzzle(String),
    #[error("puzzle ID or date is already in use by different content")]
    PuzzleConflict,
    #[error("no puzzle is available for this date")]
    DailyUnavailable,
    #[error("attempt not found")]
    AttemptNotFound,
    #[error("the requested round is unavailable in the current attempt state")]
    RoundConflict,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportOutcome {
    Inserted,
    Unchanged,
}

#[derive(Clone)]
pub struct Storage {
    pool: SqlitePool,
}

impl Storage {
    pub async fn connect(database_url: &str) -> Result<Self> {
        let options = SqliteConnectOptions::from_str(database_url)?
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .foreign_keys(true)
            .pragma("recursive_triggers", "ON")
            .busy_timeout(Duration::from_secs(5));
        let connections =
            if database_url.contains(":memory:") || database_url.contains("mode=memory") {
                1
            } else {
                8
            };
        let pool = SqlitePoolOptions::new()
            .max_connections(connections)
            .connect_with(options)
            .await?;
        sqlx::migrate!().run(&pool).await?;
        Ok(Self { pool })
    }

    pub async fn import_puzzle(&self, puzzle: &Puzzle) -> Result<ImportOutcome> {
        puzzle.validate().map_err(StorageError::InvalidPuzzle)?;
        // Serialize the typed puzzle so input key ordering and whitespace do not affect its hash.
        let content = serde_json::to_string(puzzle)
            .map_err(|error| StorageError::InvalidPuzzle(error.to_string()))?;
        let hash = format!("{:x}", Sha256::digest(content.as_bytes()));
        let mut transaction = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let existing = sqlx::query_scalar::<_, String>(
            "SELECT content_hash FROM puzzles WHERE id = ? OR date = ?",
        )
        .bind(&puzzle.id)
        .bind(&puzzle.date)
        .fetch_optional(&mut *transaction)
        .await?;

        let outcome = match existing {
            Some(existing_hash) if existing_hash == hash => ImportOutcome::Unchanged,
            Some(_) => return Err(StorageError::PuzzleConflict),
            None => {
                sqlx::query("INSERT INTO puzzles (id, date, content_json, content_hash) VALUES (?, ?, ?, ?)")
                    .bind(&puzzle.id)
                    .bind(&puzzle.date)
                    .bind(&content)
                    .bind(&hash)
                    .execute(&mut *transaction)
                    .await?;
                ImportOutcome::Inserted
            }
        };
        transaction.commit().await?;
        Ok(outcome)
    }

    pub async fn upsert_user(&self, discord_id: &str, name: &str) -> Result<User> {
        let (id, name) = sqlx::query_as::<_, (String, String)>(
            "INSERT INTO users (id, discord_id, name) VALUES (?, ?, ?)
             ON CONFLICT (discord_id) DO UPDATE SET name = excluded.name RETURNING id, name",
        )
        .bind(new_id())
        .bind(discord_id)
        .bind(name)
        .fetch_one(&self.pool)
        .await?;
        Ok(User { id, name })
    }

    pub async fn create_session(
        &self,
        user_id: &str,
        token_hash: &str,
        expires_at: i64,
    ) -> Result<()> {
        sqlx::query("INSERT INTO sessions (token_hash, user_id, expires_at) VALUES (?, ?, ?)")
            .bind(token_hash)
            .bind(user_id)
            .bind(expires_at)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn session_user(&self, token_hash: &str, now: i64) -> Result<Option<User>> {
        let row = sqlx::query_as::<_, (String, String)>(
            "SELECT users.id, users.name FROM sessions JOIN users ON users.id = sessions.user_id
             WHERE sessions.token_hash = ? AND sessions.expires_at > ?",
        )
        .bind(token_hash)
        .bind(now)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|(id, name)| User { id, name }))
    }

    pub async fn delete_session(&self, token_hash: &str) -> Result<()> {
        sqlx::query("DELETE FROM sessions WHERE token_hash = ?")
            .bind(token_hash)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

async fn daily_puzzle_id(connection: &mut SqliteConnection, date: &str) -> Result<String> {
    sqlx::query_scalar("SELECT id FROM puzzles WHERE date = ?")
        .bind(date)
        .fetch_optional(connection)
        .await?
        .ok_or(StorageError::DailyUnavailable)
}

fn new_id() -> String {
    Uuid::new_v4().to_string()
}
