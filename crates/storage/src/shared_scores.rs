use krillion_domain::SharedScore;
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

impl Storage {
    pub async fn save_shared_score(
        &self,
        guild_id: &str,
        user_id: &str,
        username: &str,
        local_date: &str,
        score: &SharedScore,
        now: i64,
    ) -> Result<()> {
        let tiers = serde_json::to_string(&score.tiers).expect("tiers always serialize");
        sqlx::query(
            "INSERT INTO shared_scores(guild_id,user_id,username,local_date,puzzle_number,score,tiers_json,updated_at)
             VALUES(?,?,?,?,?,?,?,?)
             ON CONFLICT(guild_id,user_id,local_date) DO UPDATE SET
               username=excluded.username,puzzle_number=excluded.puzzle_number,score=excluded.score,
               tiers_json=excluded.tiers_json,updated_at=excluded.updated_at",
        )
        .bind(guild_id).bind(user_id).bind(username).bind(local_date)
        .bind(i64::from(score.puzzle_number)).bind(i64::from(score.score)).bind(tiers).bind(now)
        .execute(&self.pool).await?;
        Ok(())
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
