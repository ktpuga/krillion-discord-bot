use krillion_domain::{Answer, Prompt, Puzzle, ROUND_COUNT, ROUND_MS, Tier, parse_shared_score};
use tempfile::TempDir;

use super::*;

const TODAY: &str = "2026-12-16";
const TOMORROW: &str = "2026-12-17";

fn puzzle(id: &str, date: &str) -> Puzzle {
    Puzzle {
        schema_version: 1,
        id: id.into(),
        date: date.into(),
        prompts: (0..ROUND_COUNT)
            .map(|index| Prompt {
                id: format!("prompt-{index}"),
                text: format!("Prompt {index}"),
                answers: vec![
                    Answer {
                        canonical: "Cuttlefish".into(),
                        aliases: vec!["Common cuttlefish".into()],
                        tier: Tier::Krillion,
                    },
                    Answer {
                        canonical: "Squid".into(),
                        aliases: Vec::new(),
                        tier: Tier::Plankton,
                    },
                ],
            })
            .collect(),
    }
}

async fn fixture() -> (TempDir, String, Storage) {
    let directory = tempfile::tempdir().unwrap();
    let database_url = format!(
        "sqlite://{}",
        directory
            .path()
            .join("test.db")
            .to_string_lossy()
            .replace('\\', "/")
    );
    let storage = Storage::connect(&database_url).await.unwrap();
    storage
        .import_puzzle(&puzzle("today", TODAY))
        .await
        .unwrap();
    (directory, database_url, storage)
}

#[tokio::test]
async fn shared_scores_track_first_player_and_ignore_replayed_messages() {
    let (_directory, _, storage) = fixture().await;
    let score = parse_shared_score("Krillion #158 🦐\n195\n🫧🐟🐟⬛🫧🏮🐟").unwrap();
    assert!(storage.claim_score_message("message-1").await.unwrap());
    assert!(!storage.claim_score_message("message-1").await.unwrap());
    assert!(
        storage
            .save_shared_score("guild", "a", "Alice", TODAY, &score, None, 1)
            .await
            .unwrap()
    );
    assert!(
        !storage
            .save_shared_score("guild", "b", "Bob", TODAY, &score, None, 2)
            .await
            .unwrap()
    );
    assert!(
        !storage
            .save_shared_score("guild", "a", "Alice", TODAY, &score, None, 3)
            .await
            .unwrap()
    );
    assert_eq!(
        storage.shared_player_summary("guild", TODAY).await.unwrap(),
        ("Alice".into(), 2)
    );
    assert_eq!(storage.shared_days("guild").await.unwrap(), vec![TODAY]);
    storage
        .record_score_channel("guild", TODAY, "channel-a")
        .await
        .unwrap();
    storage
        .record_score_channel("guild", TODAY, "channel-b")
        .await
        .unwrap();
    assert_eq!(
        storage
            .claim_final_card("guild", TODAY)
            .await
            .unwrap()
            .as_deref(),
        Some("channel-a")
    );
    assert!(
        storage
            .claim_final_card("guild", TODAY)
            .await
            .unwrap()
            .is_none()
    );
    storage
        .finish_final_card("guild", TODAY, None)
        .await
        .unwrap();
    assert_eq!(
        storage
            .claim_final_card("guild", TODAY)
            .await
            .unwrap()
            .as_deref(),
        Some("channel-a")
    );
    storage
        .finish_final_card("guild", TODAY, Some(4))
        .await
        .unwrap();
    assert!(
        storage
            .claim_final_card("guild", TODAY)
            .await
            .unwrap()
            .is_none()
    );
    let cards = storage.score_cards("guild", TODAY).await.unwrap();
    assert_eq!(cards.len(), 2);
    assert_eq!(cards[0].tiers.len(), 7);
    assert_eq!(cards[0].symbols, score.symbols);
}

#[tokio::test]
async fn migrations_enable_wal_and_foreign_keys_and_protect_imported_puzzles() {
    let (_directory, _, storage) = fixture().await;
    let journal: String = sqlx::query_scalar("PRAGMA journal_mode")
        .fetch_one(&storage.pool)
        .await
        .unwrap();
    let foreign_keys: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
        .fetch_one(&storage.pool)
        .await
        .unwrap();
    assert_eq!(journal, "wal");
    assert_eq!(foreign_keys, 1);

    let original = puzzle("today", TODAY);
    let pretty = serde_json::to_string_pretty(&original).unwrap();
    let reloaded: Puzzle = serde_json::from_str(&pretty).unwrap();
    assert_eq!(
        storage.import_puzzle(&reloaded).await.unwrap(),
        ImportOutcome::Unchanged
    );
    let mut revised = original.clone();
    revised.prompts[0].text = "A replacement prompt".into();
    assert!(matches!(
        storage.import_puzzle(&revised).await,
        Err(StorageError::PuzzleConflict)
    ));
    assert!(matches!(
        storage.import_puzzle(&puzzle("alternate", TODAY)).await,
        Err(StorageError::PuzzleConflict)
    ));
    assert!(matches!(
        storage.import_puzzle(&puzzle("today", TOMORROW)).await,
        Err(StorageError::PuzzleConflict)
    ));

    let replacement = sqlx::query(
        "INSERT OR REPLACE INTO puzzles (id, date, content_json, content_hash)
         VALUES ('today', '2026-12-16', '{}', 'replacement')",
    )
    .execute(&storage.pool)
    .await;
    assert!(replacement.is_err());
    let persisted: String = sqlx::query_scalar("SELECT content_json FROM puzzles WHERE date = ?")
        .bind(TODAY)
        .fetch_one(&storage.pool)
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Puzzle>(&persisted).unwrap(),
        original
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn duplicate_attempts_round_starts_and_answers_are_idempotent() {
    let (_directory, _, storage) = fixture().await;
    let user = storage.upsert_user("100", "Player").await.unwrap();
    let (first, second) = tokio::join!(
        storage.start_attempt(&user.id, TODAY, 1_000),
        storage.start_attempt(&user.id, TODAY, 1_000),
    );
    let first = first.unwrap();
    let second = second.unwrap();
    assert_eq!(first, second);
    assert_eq!(first.status, AttemptStatus::Ready);
    assert!(first.round.is_none());
    assert!(first.results.is_empty());
    let attempts: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM attempts")
        .fetch_one(&storage.pool)
        .await
        .unwrap();
    assert_eq!(attempts, 1);

    let id = &first.id;
    let (first, second) = tokio::join!(
        storage.next_round(&user.id, id, 0, 1_001),
        storage.next_round(&user.id, id, 0, 1_002),
    );
    let active = first.unwrap().round.unwrap();
    assert_eq!(Some(&active), second.unwrap().round.as_ref());
    assert!(matches!(active.deadline - ROUND_MS, 1_001 | 1_002));
    let view = storage.daily(&user.id, TODAY, 2_000).await.unwrap();
    let serialized = serde_json::to_string(&view).unwrap();
    assert!(!serialized.contains("Cuttlefish"));
    assert!(!serialized.contains("Squid"));

    let (first, second) = tokio::join!(
        storage.answer(&user.id, id, 0, Some(" COMMON\t CUTTLEFISH "), 2_000),
        storage.answer(&user.id, id, 0, Some("squid"), 2_000),
    );
    let result = first.unwrap();
    assert_eq!(result, second.unwrap());
    assert_eq!(result.status, AttemptStatus::Ready);
    assert_eq!(result.results.len(), 1);
    assert!(matches!(result.score, 100 | 10));
    assert_eq!(result.depth, result.score * 10);
    let canonical = if result.score == 100 {
        "Cuttlefish"
    } else {
        "Squid"
    };
    assert_eq!(result.results[0].canonical.as_deref(), Some(canonical));

    let fresh = storage.next_round(&user.id, id, 1, 3_000).await.unwrap();
    let retry = storage.next_round(&user.id, id, 0, 4_000).await.unwrap();
    assert_eq!(fresh.round, retry.round);
    assert_eq!(retry.round.unwrap().deadline, 3_000 + ROUND_MS);
    let retry = storage.answer(&user.id, id, 0, None, 5_000).await.unwrap();
    assert_eq!(retry.results, result.results);
    assert_eq!(retry.score, result.score);
}

#[tokio::test]
async fn deadline_survives_restart_and_old_attempt_can_finish_after_day_rollover() {
    let (_directory, url, storage) = fixture().await;
    let user = storage.upsert_user("100", "Player").await.unwrap();
    let other = storage.upsert_user("200", "Other").await.unwrap();
    let attempt = storage.start_attempt(&user.id, TODAY, 100).await.unwrap();
    let active = storage
        .next_round(&user.id, &attempt.id, 0, 1_000)
        .await
        .unwrap();
    let deadline = active.round.unwrap().deadline;
    storage.pool.close().await;

    let storage = Storage::connect(&url).await.unwrap();
    let resumed = storage
        .read_attempt(&user.id, &attempt.id, deadline - 1)
        .await
        .unwrap();
    assert_eq!(resumed.round.unwrap().deadline, deadline);
    assert!(matches!(
        storage.read_attempt(&other.id, &attempt.id, deadline).await,
        Err(StorageError::AttemptNotFound)
    ));
    assert!(matches!(
        storage.daily(&user.id, TOMORROW, deadline).await,
        Err(StorageError::DailyUnavailable)
    ));
    storage
        .import_puzzle(&puzzle("tomorrow", TOMORROW))
        .await
        .unwrap();
    let timed_out = storage
        .answer(&user.id, &attempt.id, 0, Some("Cuttlefish"), deadline)
        .await
        .unwrap();
    assert_eq!(timed_out.status, AttemptStatus::Ready);
    assert_eq!(timed_out.results[0].outcome, "timeout");
    assert_eq!(timed_out.score, 0);
    let today = storage.daily(&user.id, TOMORROW, deadline).await.unwrap();
    assert_eq!(today.puzzle_id, "tomorrow");
    assert!(today.attempt.is_none());

    for index in 1..ROUND_COUNT as i64 {
        let now = deadline + index * ROUND_MS;
        storage
            .next_round(&user.id, &attempt.id, index, now)
            .await
            .unwrap();
        storage
            .answer(
                &user.id,
                &attempt.id,
                index,
                Some("COMMON CUTTLEFISH"),
                now + ROUND_MS - 1,
            )
            .await
            .unwrap();
    }
    let finished = storage
        .read_attempt(&user.id, &attempt.id, deadline + 8 * ROUND_MS)
        .await
        .unwrap();
    assert_eq!(finished.status, AttemptStatus::Completed);
    assert_eq!(finished.results.len(), ROUND_COUNT);
    assert_eq!((finished.score, finished.depth), (600, 6000));
    assert_eq!(finished.date, TODAY);
}

#[tokio::test]
async fn leaderboard_filters_attempts_and_ranks_ties_by_completion_then_id() {
    let (_directory, _, storage) = fixture().await;
    let player = storage.upsert_user("100", "Player").await.unwrap();
    let peer = storage.upsert_user("200", "Peer").await.unwrap();
    let third = storage.upsert_user("300", "Third").await.unwrap();
    let fourth = storage.upsert_user("400", "Fourth").await.unwrap();
    let observer = storage.upsert_user("500", "Observer").await.unwrap();
    storage.start_attempt(&observer.id, TODAY, 0).await.unwrap();

    let mut tied = Vec::new();
    for (user, start) in [(&player, 0), (&peer, 0), (&third, 5), (&fourth, 0)] {
        let attempt = storage.start_attempt(&user.id, TODAY, 0).await.unwrap();
        for index in 0..ROUND_COUNT as i64 {
            storage
                .next_round(&user.id, &attempt.id, index, start + index * 10)
                .await
                .unwrap();
            if user == &fourth && index == ROUND_COUNT as i64 - 1 {
                break;
            }
            let answer = if user != &fourth && index == 0 {
                Some("Squid")
            } else {
                None
            };
            storage
                .answer(&user.id, &attempt.id, index, answer, start + index * 10 + 1)
                .await
                .unwrap();
        }
        if user == &player || user == &peer {
            tied.push((attempt.id, user.name.as_str()));
        }
    }
    tied.sort_unstable();
    let ranked = storage
        .leaderboard(&player.id, TODAY, ROUND_MS + 59)
        .await
        .unwrap();
    assert_eq!(ranked.len(), 3);
    let ranked = storage
        .leaderboard(&player.id, TODAY, ROUND_MS + 60)
        .await
        .unwrap();
    assert_eq!(
        ranked.iter().map(|e| e.rank).collect::<Vec<_>>(),
        [1, 1, 1, 4]
    );
    assert_eq!(
        ranked.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
        [tied[0].1, tied[1].1, "Third", "Fourth"]
    );
    assert_eq!(ranked.iter().find(|e| e.is_me).unwrap().depth, 100);
    assert_eq!(ranked[3].score, 0);
}

#[tokio::test]
async fn sessions_follow_user_updates_and_expire_or_revoke() {
    let (_directory, _, storage) = fixture().await;
    let initial = storage.upsert_user("100", "Initial").await.unwrap();
    storage
        .create_session(&initial.id, "first-hash", 10)
        .await
        .unwrap();
    storage
        .create_session(&initial.id, "second-hash", 10)
        .await
        .unwrap();
    let renamed = storage.upsert_user("100", "Renamed").await.unwrap();
    assert_eq!(initial.id, renamed.id);
    assert_eq!(
        storage.session_user("first-hash", 9).await.unwrap(),
        Some(renamed)
    );
    assert!(
        storage
            .session_user("first-hash", 10)
            .await
            .unwrap()
            .is_none()
    );
    storage.delete_session("second-hash").await.unwrap();
    assert!(
        storage
            .session_user("second-hash", 9)
            .await
            .unwrap()
            .is_none()
    );
}
