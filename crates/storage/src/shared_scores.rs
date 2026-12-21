use krillion_domain::{SharedScore, Tier};
use serde::Serialize;

use crate::{Result, Storage};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedScoreEntry {
    pub rank: i64,
    pub user_id: String,
    pub username: String,
    pub score: i64,
    pub puzzle_number: i64,
    pub local_date: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct ScoreCardEntry {
    pub rank: i64,
    pub user_id: String,
    pub username: String,
    pub score: i64,
    pub puzzle_number: i64,
    pub tiers: Vec<Option<Tier>>,
    pub symbols: Vec<String>,
    pub avatar_hash: Option<String>,
}

impl Storage {
    pub async fn claim_score_message(&self, message_id: &str) -> Result<bool> {
        let result =
            sqlx::query("INSERT OR IGNORE INTO processed_score_messages(message_id) VALUES(?)")
                .bind(message_id)
                .execute(&self.pool)
                .await?;
        Ok(result.rows_affected() == 1)
    }
    #[allow(clippy::too_many_arguments)]
    pub async fn save_shared_score(
        &self,
        guild_id: &str,
        user_id: &str,
        username: &str,
        local_date: &str,
        score: &SharedScore,
        avatar_hash: Option<&str>,
        now: i64,
    ) -> Result<bool> {
        let tiers = serde_json::to_string(&score.tiers).expect("tiers always serialize");
        let symbols = serde_json::to_string(&score.symbols).expect("symbols always serialize");
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let existing: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM shared_scores WHERE guild_id=? AND local_date=?",
        )
        .bind(guild_id)
        .bind(local_date)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO shared_scores(guild_id,user_id,username,local_date,puzzle_number,score,tiers_json,symbols_json,avatar_hash,updated_at)
             VALUES(?,?,?,?,?,?,?,?,?,?)
             ON CONFLICT(guild_id,user_id,local_date) DO UPDATE SET
               username=excluded.username,puzzle_number=excluded.puzzle_number,score=excluded.score,
               tiers_json=excluded.tiers_json,symbols_json=excluded.symbols_json,
               avatar_hash=COALESCE(excluded.avatar_hash,shared_scores.avatar_hash),
               updated_at=excluded.updated_at",
        )
        .bind(guild_id).bind(user_id).bind(username).bind(local_date)
        .bind(i64::from(score.puzzle_number)).bind(i64::from(score.score)).bind(tiers).bind(symbols)
        .bind(avatar_hash).bind(now)
        .execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(existing == 0)
    }

    pub async fn score_cards(&self, guild_id: &str, day: &str) -> Result<Vec<ScoreCardEntry>> {
        let rows = sqlx::query_as::<_, (i64, String, String, i64, i64, String, Option<String>, Option<String>)>(
            "SELECT RANK() OVER (ORDER BY score DESC),user_id,username,score,puzzle_number,tiers_json,symbols_json,avatar_hash
             FROM shared_scores WHERE guild_id=? AND local_date=? ORDER BY score DESC,updated_at,user_id",
        )
        .bind(guild_id)
        .bind(day)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(rank, user_id, username, score, puzzle_number, tiers, symbols, avatar_hash)| {
                    ScoreCardEntry {
                        rank,
                        user_id,
                        username,
                        score,
                        puzzle_number,
                        tiers: serde_json::from_str(&tiers).unwrap_or_default(),
                        symbols: symbols
                            .as_deref()
                            .and_then(|value| serde_json::from_str(value).ok())
                            .unwrap_or_default(),
                        avatar_hash,
                    }
                },
            )
            .collect())
    }

    pub async fn record_score_channel(
        &self,
        guild_id: &str,
        day: &str,
        channel_id: &str,
    ) -> Result<()> {
        sqlx::query(
            "INSERT OR IGNORE INTO score_day_posts(guild_id,local_date,channel_id) VALUES(?,?,?)",
        )
        .bind(guild_id)
        .bind(day)
        .bind(channel_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn claim_final_card(&self, guild_id: &str, day: &str) -> Result<Option<String>> {
        let channel = sqlx::query_scalar::<_, String>(
            "UPDATE score_day_posts SET posted_at=-1 WHERE guild_id=? AND local_date=? AND posted_at IS NULL RETURNING channel_id",
        )
        .bind(guild_id).bind(day).fetch_optional(&self.pool).await?;
        Ok(channel)
    }

    pub async fn finish_final_card(
        &self,
        guild_id: &str,
        day: &str,
        posted_at: Option<i64>,
    ) -> Result<()> {
        sqlx::query("UPDATE score_day_posts SET posted_at=? WHERE guild_id=? AND local_date=? AND posted_at=-1")
            .bind(posted_at).bind(guild_id).bind(day).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn recover_pending_final_cards(&self) -> Result<()> {
        sqlx::query("UPDATE score_day_posts SET posted_at=NULL WHERE posted_at=-1")
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn shared_days(&self, guild_id: &str) -> Result<Vec<String>> {
        Ok(sqlx::query_scalar::<_, String>(
            "SELECT DISTINCT local_date FROM shared_scores WHERE guild_id=? ORDER BY local_date DESC",
        )
        .bind(guild_id)
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn shared_player_summary(&self, guild_id: &str, day: &str) -> Result<(String, i64)> {
        let first = sqlx::query_scalar::<_, String>(
            "SELECT username FROM shared_scores WHERE guild_id=? AND local_date=? ORDER BY rowid LIMIT 1",
        )
        .bind(guild_id)
        .bind(day)
        .fetch_one(&self.pool)
        .await?;
        let count = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM shared_scores WHERE guild_id=? AND local_date=?",
        )
        .bind(guild_id)
        .bind(day)
        .fetch_one(&self.pool)
        .await?;
        Ok((first, count))
    }

    pub async fn shared_leaderboard(
        &self,
        guild_id: &str,
        local_date: &str,
    ) -> Result<Vec<SharedScoreEntry>> {
        Ok(sqlx::query_as::<_, (i64,String,String,i64,i64,String,i64)>(
            "SELECT RANK() OVER (ORDER BY score DESC),user_id,username,score,puzzle_number,local_date,updated_at
             FROM shared_scores WHERE guild_id=? AND local_date=? ORDER BY score DESC,updated_at,user_id LIMIT 100",
        )
        .bind(guild_id).bind(local_date).fetch_all(&self.pool).await?
        .into_iter().map(|(rank,user_id,username,score,puzzle_number,local_date,updated_at)| SharedScoreEntry{
            rank,user_id,username,score,puzzle_number,local_date,updated_at,
        }).collect())
    }

    pub async fn shared_history(
        &self,
        guild_id: &str,
        user_id: &str,
        limit: i64,
    ) -> Result<Vec<SharedScoreEntry>> {
        Ok(sqlx::query_as::<_, (i64, String, String, i64, i64, String, i64)>(
            "SELECT 1,user_id,username,score,puzzle_number,local_date,updated_at FROM shared_scores
             WHERE guild_id=? AND user_id=? ORDER BY local_date DESC LIMIT ?",
        )
        .bind(guild_id)
        .bind(user_id)
        .bind(limit.clamp(1, 100))
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(
            |(rank, user_id, username, score, puzzle_number, local_date, updated_at)| SharedScoreEntry {
                rank,
                user_id,
                username,
                score,
                puzzle_number,
                local_date,
                updated_at,
            },
        )
        .collect())
    }
}
