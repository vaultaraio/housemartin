//! A `history` against a real server: the rows that it returns, the query id and the mark of each
//! start, and that it changes nothing.

use housemartin::{History, Resolution, Runner, Section, StatementToResolve, UpCommand};

use super::failure::{create_the_missing_table, into_a_missing_table};
use crate::relay::Pause;
use crate::stored_row::StoredRow;
use crate::target::{LOCK_BY_HAND, Target, holder_by_hand};

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn history_reads_an_empty_or_busy_target_without_changing_it() {
    let target = Target::new().await;
    let other = Target::new().await;
    // The source names the ledger of another target and holds a statement that no server can
    // parse. A history reads the ledger that the runner was given and sends no statement. The
    // client reads each row by position.
    let runner = housemartin::runner!(
        target
            .client
            .clone()
            .with_database(&target.data)
            .with_validation(false),
        other.source(&[(
            "0001_bad.sql",
            "invalid SQL;\n-- housemartin:irreversible".into()
        )])
    )
    .with_ledger_database(&target.ledger)
    .expect("valid ledger name");
    let empty = runner.history().await.expect("no database yet");
    assert_eq!(empty.current_database, target.data);
    assert_eq!(empty.ledger_database, target.ledger);
    assert!(empty.rows.is_empty());
    assert!(empty.lock_holder.is_none());
    assert!(!empty.lock_guarded);
    assert!(empty.revision.is_none());
    assert!(!target.has_database(&target.ledger).await);

    target
        .execute(&format!("CREATE DATABASE {}", target.ledger))
        .await;
    assert_eq!(runner.history().await.expect("no table yet"), empty);
    assert!(!target.has_table(&target.ledger, "ledger").await);

    target.lock_by_hand(LOCK_BY_HAND).await;
    let held = holder_by_hand();
    Pause::Before(|sql| sql.starts_with("REPLACE TABLE"))
        .during(
            async |client| {
                Runner::new(
                    client.with_database(&target.data),
                    target.source(&[]),
                    "operator",
                )
                .unlock(&held)
                .await
            },
            async || {
                let busy = runner.history().await.expect("a guarded lock");
                assert_eq!(busy.lock_holder.as_ref(), Some(&held));
                assert!(busy.lock_guarded);
                assert_eq!(target.lock_comment().await, LOCK_BY_HAND);
                assert!(target.has_table(&target.ledger, "lock_guard").await);
            },
        )
        .await
        .expect("the unlock completes");
    let rows = target.rows().await;
    let cleared = runner.history().await.expect("the unlock was recorded");
    assert_eq!(cleared.rows.len(), 1);
    assert_eq!(cleared.rows[0].row.kind, "unlocked");
    assert_eq!(cleared.rows[0].message, LOCK_BY_HAND);
    assert!(cleared.rows[0].query_id.is_none());
    assert_eq!(
        cleared.revision,
        runner.status().await.expect("status").revision()
    );
    assert!(cleared.revision.is_some());
    assert_eq!(target.rows().await, rows);
    assert!(!target.has_database(&other.ledger).await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn history_keeps_each_start_after_a_lost_reply() {
    let target = Target::new().await;
    let insert = into_a_missing_table(&target);
    let files = [(
        "0001_first.sql",
        format!("{insert};\n-- housemartin:irreversible\n"),
    )];
    // The client of the caller has the query cache on. This test reads two histories that differ,
    // so a history that came from the cache would fail it.
    let runner = Runner::new(
        target.client_with_query_cache(),
        target.source(&files),
        "release 1",
    )
    .with_label("first");
    assert_eq!(
        runner
            .up(UpCommand::All)
            .await
            .expect_err("missing table")
            .kind(),
        "statement-failed"
    );
    let statement = StatementToResolve {
        version: 1,
        section: Section::Up,
        position: 1,
    };
    runner
        .resolve(statement, Resolution::NotRun, target.revision().await)
        .await
        .expect("the table was absent");
    create_the_missing_table(&target).await;
    let up = async |client| {
        Runner::new(client, target.source(&files), "release 2")
            .with_label("retry")
            .up(UpCommand::All)
            .await
    };
    let lost =
        Pause::LoseEveryAnswer(|body| body.contains("started") || body.ends_with("WHERE seq = 4"))
            .during(up, async || {
                let busy = runner.history().await.expect("read during up");
                assert!(busy.lock_holder.is_some());
                assert!(!busy.lock_guarded);
                assert!(busy.rows[3].missing_outcome);
            })
            .await
            .expect_err("the answer to row 4 was lost");
    assert_eq!(lost.kind(), "request-failed");
    runner
        .resolve(statement, Resolution::NotRun, target.revision().await)
        .await
        .expect("nothing was sent");
    let lost =
        Pause::LoseEveryAnswer(|body| body.contains("finished") || body.ends_with("WHERE seq = 7"))
            .during(up, async || {})
            .await
            .expect_err("the answer to row 7 was lost");
    assert_eq!(lost.kind(), "outcome-not-written");
    target.up(&files).await;
    let stored = target.rows().await;
    let history = runner.history().await.expect("checked attempts");
    assert_eq!(history.rows.len(), 8);
    assert_eq!(
        history
            .rows
            .iter()
            .map(|returned| returned.row.kind.as_str())
            .collect::<Vec<_>>(),
        [
            "started", "unknown", "resolved", "started", "resolved", "started", "finished",
            "applied"
        ]
    );
    check_recorded_attempts(&target, &history, &stored).await;
    assert_eq!(
        target
            .value::<u64>(&format!(
                "SELECT count() FROM {}.missing LIMIT 1",
                target.data
            ))
            .await,
        1
    );
    assert_eq!(target.rows().await, stored);
}

/// Compares every column of every row of the history with the row that the ledger stores, and
/// checks that each start has its query id and that only the start of row 4 is marked.
async fn check_recorded_attempts(target: &Target, history: &History, stored: &[StoredRow]) {
    assert_eq!(history.rows.len(), stored.len());
    for (returned, row) in history.rows.iter().zip(stored) {
        assert_eq!(returned.row.sequence_number, row.seq);
        assert_eq!(returned.row.kind, row.kind);
        assert_eq!(returned.row.format, row.format);
        assert_eq!(returned.row.version, row.version);
        assert_eq!(returned.row.name, row.name);
        assert_eq!(returned.row.section, row.section);
        assert_eq!(returned.row.position, row.position);
        assert_eq!(returned.row.text, row.text);
        assert_eq!(returned.row.checksum, row.checksum);
        assert_eq!(returned.row.down, row.down);
        assert_eq!(returned.row.ran, row.ran);
        assert_eq!(returned.error_code, row.error_code);
        assert_eq!(returned.message, row.message);
        assert_eq!(returned.elapsed_ms, row.elapsed_ms);
        assert_eq!(returned.user, row.user);
        assert_eq!(returned.build, row.build);
        assert_eq!(returned.label, row.label);
        assert_eq!(
            returned.at,
            target
                .value::<String>(&format!(
                    "SELECT toString(at) FROM {}.ledger WHERE seq = {} LIMIT 1",
                    target.ledger, row.seq
                ))
                .await
        );
        assert_eq!(returned.missing_outcome, row.seq == 4);
        assert_eq!(
            returned.query_id,
            (row.kind == "started").then(|| format!("{}-{}", target.ledger, row.seq))
        );
    }
}
