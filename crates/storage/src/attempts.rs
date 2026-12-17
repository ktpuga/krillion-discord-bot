use krillion_domain::{Prompt, Puzzle, ROUND_COUNT, ROUND_MS};
use sqlx::{FromRow, SqliteConnection};

use crate::{
    Attempt, AttemptStatus, CurrentRound, Daily, Entry, Result, RoundResult, Storage, StorageError,
    daily_puzzle_id, new_id,
};

const FINAL_ROUND_INDEX: i64 = ROUND_COUNT as i64 - 1;
const METERS_PER_POINT: i64 = 10;

impl Storage {
    pub async fn daily(&self, user_id: &str, date: &str, now: i64) -> Result<Daily> {
        let mut transaction = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let puzzle_id = daily_puzzle_id(&mut transaction, date).await?;
        let attempt_id = find_attempt(&mut transaction, user_id, &puzzle_id).await?;
        let attempt = match attempt_id {
            Some(id) => {
                let state = State::load_current(&mut transaction, user_id, &id, now).await?;
                Some(state.into_view(now))
            }
            None => None,
        };
        transaction.commit().await?;
        Ok(Daily { puzzle_id, attempt })
    }

    pub async fn start_attempt(&self, user_id: &str, date: &str, now: i64) -> Result<Attempt> {
        let mut transaction = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let puzzle_id = daily_puzzle_id(&mut transaction, date).await?;
        sqlx::query(
            "INSERT INTO attempts (id, user_id, puzzle_id) VALUES (?, ?, ?)
             ON CONFLICT (user_id, puzzle_id) DO NOTHING",
        )
        .bind(new_id())
        .bind(user_id)
        .bind(&puzzle_id)
        .execute(&mut *transaction)
        .await?;
        let id = find_attempt(&mut transaction, user_id, &puzzle_id)
            .await?
            .ok_or(StorageError::AttemptNotFound)?;
        let state = State::load_current(&mut transaction, user_id, &id, now).await?;
        transaction.commit().await?;
        Ok(state.into_view(now))
    }

    pub async fn read_attempt(&self, user_id: &str, attempt_id: &str, now: i64) -> Result<Attempt> {
        let mut transaction = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let state = State::load_current(&mut transaction, user_id, attempt_id, now).await?;
        transaction.commit().await?;
        Ok(state.into_view(now))
    }

    pub async fn next_round(
        &self,
        user_id: &str,
        attempt_id: &str,
        index: i64,
        now: i64,
    ) -> Result<Attempt> {
        let index = round_index(index)?;
        let mut transaction = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let mut state = State::load_current(&mut transaction, user_id, attempt_id, now).await?;
        if index >= state.rounds.len() {
            if index != state.rounds.len() || state.active_round().is_some() {
                transaction.commit().await?;
                return Err(StorageError::RoundConflict);
            }
            state.start_round(&mut transaction, index, now).await?;
        }
        transaction.commit().await?;
        Ok(state.into_view(now))
    }

    pub async fn answer(
        &self,
        user_id: &str,
        attempt_id: &str,
        index: i64,
        answer: Option<&str>,
        now: i64,
    ) -> Result<Attempt> {
        let index = round_index(index)?;
        let mut transaction = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let mut state = State::load_current(&mut transaction, user_id, attempt_id, now).await?;
        let Some(round) = state.rounds.get(index) else {
            transaction.commit().await?;
            return Err(StorageError::RoundConflict);
        };
        if round.outcome.is_none() {
            let resolution = Resolution::from_answer(&state.puzzle.prompts[index], answer, now);
            state
                .resolve_round(&mut transaction, index, resolution)
                .await?;
        }
        transaction.commit().await?;
        Ok(state.into_view(now))
    }

    pub async fn leaderboard(&self, user_id: &str, date: &str, now: i64) -> Result<Vec<Entry>> {
        let mut transaction = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let puzzle_id = daily_puzzle_id(&mut transaction, date).await?;
        // Expire rounds even if the player closed the Activity before submitting an answer.
        sqlx::query(
            "UPDATE rounds SET outcome = 'timeout', resolved_at = deadline
             WHERE resolved_at IS NULL AND deadline <= ?
               AND attempt_id IN (SELECT id FROM attempts WHERE puzzle_id = ?)",
        )
        .bind(now)
        .bind(&puzzle_id)
        .execute(&mut *transaction)
        .await?;
        sqlx::query(
            "UPDATE attempts SET completed_at = (
                 SELECT resolved_at FROM rounds
                 WHERE attempt_id = attempts.id AND round_index = ?
             )
             WHERE puzzle_id = ? AND completed_at IS NULL AND EXISTS (
                 SELECT 1 FROM rounds
                 WHERE attempt_id = attempts.id AND round_index = ? AND resolved_at IS NOT NULL
             )",
        )
        .bind(FINAL_ROUND_INDEX)
        .bind(&puzzle_id)
        .bind(FINAL_ROUND_INDEX)
        .execute(&mut *transaction)
        .await?;
        let rows = sqlx::query_as::<_, (i64, String, i64, bool)>(
            "SELECT RANK() OVER (ORDER BY attempts.score DESC), users.name, attempts.score,
                    attempts.user_id = ?
             FROM attempts JOIN users ON users.id = attempts.user_id
             WHERE attempts.puzzle_id = ? AND attempts.completed_at IS NOT NULL
             ORDER BY attempts.score DESC, attempts.completed_at, attempts.id",
        )
        .bind(user_id)
        .bind(&puzzle_id)
        .fetch_all(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(rows
            .into_iter()
            .map(|(rank, name, score, is_me)| Entry {
                rank,
                name,
                score,
                depth: score * METERS_PER_POINT,
                is_me,
            })
            .collect())
    }
}

#[derive(FromRow)]
struct AttemptRow {
    id: String,
    score: i64,
    completed_at: Option<i64>,
    content_json: String,
}

#[derive(FromRow)]
struct RoundRow {
    round_index: i64,
    deadline: i64,
    outcome: Option<String>,
    answer: Option<String>,
    canonical: Option<String>,
    tier: Option<String>,
    points: i64,
}

struct Resolution<'a> {
    outcome: &'static str,
    answer: Option<&'a str>,
    canonical: Option<String>,
    tier: Option<&'static str>,
    points: i64,
    resolved_at: i64,
}

impl<'a> Resolution<'a> {
    fn from_answer(prompt: &Prompt, answer: Option<&'a str>, now: i64) -> Self {
        let answer = answer.map(str::trim);
        let matched = answer.and_then(|answer| prompt.lookup(answer));
        let outcome = match (matched, answer) {
            (Some(_), _) => "matched",
            (None, Some(_)) => "invalid",
            (None, None) => "skipped",
        };
        Self {
            outcome,
            answer,
            canonical: matched.map(|answer| answer.canonical.clone()),
            tier: matched.map(|answer| answer.tier.as_str()),
            points: matched.map_or(0, |answer| i64::from(answer.tier.points())),
            resolved_at: now,
        }
    }

    fn timeout(deadline: i64) -> Self {
        Self {
            outcome: "timeout",
            answer: None,
            canonical: None,
            tier: None,
            points: 0,
            resolved_at: deadline,
        }
    }
}

struct State {
    id: String,
    score: i64,
    completed_at: Option<i64>,
    puzzle: Puzzle,
    rounds: Vec<RoundRow>,
}

impl State {
    async fn load_current(
        connection: &mut SqliteConnection,
        user_id: &str,
        attempt_id: &str,
        now: i64,
    ) -> Result<Self> {
        let row = sqlx::query_as::<_, AttemptRow>(
            "SELECT attempts.id, attempts.score, attempts.completed_at, puzzles.content_json
             FROM attempts JOIN puzzles ON puzzles.id = attempts.puzzle_id
             WHERE attempts.id = ? AND attempts.user_id = ?",
        )
        .bind(attempt_id)
        .bind(user_id)
        .fetch_optional(&mut *connection)
        .await?
        .ok_or(StorageError::AttemptNotFound)?;
        let rounds = sqlx::query_as::<_, RoundRow>(
            "SELECT round_index, deadline, outcome, answer, canonical, tier, points
             FROM rounds WHERE attempt_id = ? ORDER BY round_index",
        )
        .bind(attempt_id)
        .fetch_all(&mut *connection)
        .await?;
        let puzzle: Puzzle = serde_json::from_str(&row.content_json)
            .map_err(|error| sqlx::Error::Decode(Box::new(error)))?;
        let mut state = Self {
            id: row.id,
            score: row.score,
            completed_at: row.completed_at,
            puzzle,
            rounds,
        };
        if let Some(round) = state.active_round().filter(|round| now >= round.deadline) {
            let index = round.round_index as usize;
            let resolution = Resolution::timeout(round.deadline);
            state.resolve_round(connection, index, resolution).await?;
        }
        Ok(state)
    }

    fn active_round(&self) -> Option<&RoundRow> {
        self.rounds.last().filter(|round| round.outcome.is_none())
    }

    async fn start_round(
        &mut self,
        connection: &mut SqliteConnection,
        index: usize,
        now: i64,
    ) -> Result<()> {
        let deadline = now + ROUND_MS;
        sqlx::query(
            "INSERT INTO rounds (attempt_id, round_index, started_at, deadline) VALUES (?, ?, ?, ?)",
        )
        .bind(&self.id)
        .bind(index as i64)
        .bind(now)
        .bind(deadline)
        .execute(connection)
        .await?;
        self.rounds.push(RoundRow {
            round_index: index as i64,
            deadline,
            outcome: None,
            answer: None,
            canonical: None,
            tier: None,
            points: 0,
        });
        Ok(())
    }

    async fn resolve_round(
        &mut self,
        connection: &mut SqliteConnection,
        index: usize,
        resolution: Resolution<'_>,
    ) -> Result<()> {
        sqlx::query(
            "UPDATE rounds SET outcome = ?, answer = ?, canonical = ?, tier = ?, points = ?, resolved_at = ?
             WHERE attempt_id = ? AND round_index = ?",
        )
        .bind(resolution.outcome)
        .bind(resolution.answer)
        .bind(resolution.canonical.as_deref())
        .bind(resolution.tier)
        .bind(resolution.points)
        .bind(resolution.resolved_at)
        .bind(&self.id)
        .bind(index as i64)
        .execute(&mut *connection)
        .await?;

        let completed_at = (index as i64 == FINAL_ROUND_INDEX).then_some(resolution.resolved_at);
        sqlx::query("UPDATE attempts SET score = score + ?, completed_at = ? WHERE id = ?")
            .bind(resolution.points)
            .bind(completed_at)
            .bind(&self.id)
            .execute(connection)
            .await?;

        let round = &mut self.rounds[index];
        round.outcome = Some(resolution.outcome.to_owned());
        round.answer = resolution.answer.map(str::to_owned);
        round.canonical = resolution.canonical;
        round.tier = resolution.tier.map(str::to_owned);
        round.points = resolution.points;
        self.score += resolution.points;
        self.completed_at = completed_at;
        Ok(())
    }

    fn into_view(self, now: i64) -> Attempt {
        let round = self.active_round().map(|round| CurrentRound {
            index: round.round_index,
            text: self.puzzle.prompts[round.round_index as usize].text.clone(),
            deadline: round.deadline,
        });
        let status = if self.completed_at.is_some() {
            AttemptStatus::Completed
        } else if round.is_some() {
            AttemptStatus::Active
        } else {
            AttemptStatus::Ready
        };
        let results = self
            .rounds
            .into_iter()
            .filter_map(|round| {
                let outcome = round.outcome?;
                Some(RoundResult {
                    index: round.round_index,
                    text: self.puzzle.prompts[round.round_index as usize].text.clone(),
                    answer: round.answer,
                    canonical: round.canonical,
                    tier: round.tier,
                    points: round.points,
                    outcome,
                })
            })
            .collect();
        Attempt {
            id: self.id,
            puzzle_id: self.puzzle.id,
            date: self.puzzle.date,
            status,
            score: self.score,
            depth: self.score * METERS_PER_POINT,
            round,
            results,
            server_now: now,
        }
    }
}

async fn find_attempt(
    connection: &mut SqliteConnection,
    user_id: &str,
    puzzle_id: &str,
) -> Result<Option<String>> {
    Ok(
        sqlx::query_scalar("SELECT id FROM attempts WHERE user_id = ? AND puzzle_id = ?")
            .bind(user_id)
            .bind(puzzle_id)
            .fetch_optional(connection)
            .await?,
    )
}

fn round_index(index: i64) -> Result<usize> {
    let index = usize::try_from(index).map_err(|_| StorageError::RoundConflict)?;
    if index >= ROUND_COUNT {
        return Err(StorageError::RoundConflict);
    }
    Ok(index)
}
