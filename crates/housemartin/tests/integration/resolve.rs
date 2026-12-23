//! A `resolve` against a real server: the row that it writes, and what the next `up` or `down`
//! does because of it. The test itself plays the person who checks and changes the target.

use std::num::NonZeroU64;

use housemartin::{
    DownCommand, LockHolder, Resolution, ResolveError, RunError, Runner, Section,
    StatementToResolve, UpCommand,
};

use super::failure::{failed_up, into_a_missing_table, one_table, refuse_rows_of_kind};
use super::target::{StoredRow, Target, macro_build};

/// The table that a failed statement names, as a person would create it.
async fn create_the_missing_table(target: &Target) {
    target
        .execute(&format!(
            "CREATE TABLE {}.missing (x UInt64) ENGINE = MergeTree ORDER BY x",
            target.data
        ))
        .await;
}

pub(super) async fn up(target: &Target, files: &[(&str, String)]) {
    housemartin::runner!(target.client.clone(), target.source(files))
        .up(UpCommand::All)
        .await
        .unwrap_or_else(|error| panic!("the up fails: {error}"));
}

/// Sequence number, kind, position and text of the rows after the first `skipped` ones.
pub(super) async fn rows_after(target: &Target, skipped: usize) -> Vec<(u64, String, u32, String)> {
    target
        .rows()
        .await
        .into_iter()
        .skip(skipped)
        .map(|row| (row.seq, row.kind, row.position, row.text))
        .collect()
}

pub(super) fn row(seq: u64, kind: &str, position: u32, text: &str) -> (u64, String, u32, String) {
    (seq, kind.into(), position, text.into())
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_failed_statement_resolved_as_not_run_is_sent_again_by_the_next_up() {
    let target = Target::new().await;
    let (create, _) = one_table(&target);
    let fails = into_a_missing_table(&target);
    let files = [(
        "0001_first.sql",
        format!("{create};\n{fails};\n-- housemartin:irreversible\n"),
    )];
    let error = failed_up(&target, &files).await;
    let message = error.to_string();
    for named in ["version 1", "section up", "position 2"] {
        assert!(
            message.contains(named),
            "{message:?} does not say {named:?}"
        );
    }
    let RunError::StatementFailed {
        version,
        section,
        position,
        ..
    } = error
    else {
        panic!("expected a failed statement, got {error:?}");
    };

    Runner::new(
        target.client.clone(),
        target.source(&files),
        "a build of its own",
    )
    .with_label("checked on the target")
    .resolve(
        StatementToResolve {
            version,
            section,
            position,
        },
        Resolution::NotRun,
    )
    .await
    .expect("the statement can be resolved");

    let resolved = target
        .written_by("a build of its own", "checked on the target")
        .await
        .row(5, "resolved", 1, "first")
        .statement("up", 2, "");
    assert_eq!(target.rows().await[4..], [resolved]);
    assert!(!target.has_lock().await);

    create_the_missing_table(&target).await;
    up(&target, &files).await;

    assert_eq!(
        rows_after(&target, 5).await,
        [
            row(6, "started", 2, &fails),
            row(7, "finished", 2, ""),
            row(8, "applied", 0, ""),
        ]
    );
    let inserted: u64 = target
        .value(&format!("SELECT count() FROM {}.missing", target.data))
        .await;
    assert_eq!(inserted, 1);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_failed_statement_resolved_as_ran_is_left_out_by_the_next_up() {
    let target = Target::new().await;
    let data = &target.data;
    let (create, _) = one_table(&target);
    let fails = into_a_missing_table(&target);
    let after = format!("CREATE TABLE {data}.u (id UInt64) ENGINE = MergeTree ORDER BY id");
    let files = [(
        "0001_first.sql",
        format!("{create};\n{fails};\n{after};\n-- housemartin:irreversible\n"),
    )];
    failed_up(&target, &files).await;
    create_the_missing_table(&target).await;
    target.execute(&fails).await;

    housemartin::runner!(target.client.clone(), target.source(&files))
        .resolve(
            StatementToResolve {
                version: 1,
                section: Section::Up,
                position: 2,
            },
            Resolution::Ran,
        )
        .await
        .expect("the statement can be resolved");
    let resolved = target
        .written_by(macro_build(), "")
        .await
        .row(5, "resolved", 1, "first")
        .statement("up", 2, "");
    assert_eq!(
        target.rows().await[4..],
        [StoredRow {
            ran: true,
            ..resolved
        }]
    );

    up(&target, &files).await;

    assert_eq!(
        rows_after(&target, 5).await,
        [
            row(6, "started", 3, &after),
            row(7, "finished", 3, ""),
            row(8, "applied", 0, ""),
        ]
    );
    let inserted: u64 = target
        .value(&format!("SELECT count() FROM {data}.missing"))
        .await;
    assert_eq!(inserted, 1);
    assert!(target.has_table(data, "u").await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_finished_statement_resolved_as_not_run_is_sent_again_by_the_next_up() {
    let target = Target::new().await;
    let data = &target.data;
    let (create, _) = one_table(&target);
    let fails = into_a_missing_table(&target);
    let files = [(
        "0001_first.sql",
        format!("{create};\n{fails};\n-- housemartin:irreversible\n"),
    )];
    failed_up(&target, &files).await;
    target.execute(&format!("DROP TABLE {data}.t")).await;

    let runner = housemartin::runner!(target.client.clone(), target.source(&files));
    for position in [1, 2] {
        let statement = StatementToResolve {
            version: 1,
            section: Section::Up,
            position,
        };
        runner
            .resolve(statement, Resolution::NotRun)
            .await
            .expect("the statement can be resolved");
    }
    create_the_missing_table(&target).await;
    up(&target, &files).await;

    assert_eq!(
        rows_after(&target, 6).await,
        [
            row(7, "started", 1, &create),
            row(8, "finished", 1, ""),
            row(9, "started", 2, &fails),
            row(10, "finished", 2, ""),
            row(11, "applied", 0, ""),
        ]
    );
    assert!(target.has_table(data, "t").await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_stored_down_statement_resolved_as_ran_is_left_out_by_the_next_down() {
    let target = Target::new().await;
    let data = &target.data;
    let create =
        |table| format!("CREATE TABLE {data}.{table} (id UInt64) ENGINE = MergeTree ORDER BY id");
    let files = [(
        "0001_first.sql",
        format!(
            "{};\n{};\n-- housemartin:down\nDROP TABLE {data}.a;\nDROP TABLE {data}.b;\n",
            create("a"),
            create("b")
        ),
    )];
    up(&target, &files).await;
    target.execute(&format!("DROP TABLE {data}.a")).await;
    // The source no longer holds the migration, so the name comes from the ledger.
    let runner = housemartin::runner!(target.client.clone(), target.source(&[]));

    runner
        .resolve(
            StatementToResolve {
                version: 1,
                section: Section::Down,
                position: 1,
            },
            Resolution::Ran,
        )
        .await
        .expect("the statement can be resolved");

    let resolved = target
        .written_by(macro_build(), "")
        .await
        .row(6, "resolved", 1, "first")
        .statement("down", 1, "");
    assert_eq!(
        target.rows().await[5..],
        [StoredRow {
            ran: true,
            ..resolved
        }]
    );

    runner
        .down(DownCommand::Count(NonZeroU64::MIN))
        .await
        .expect("the down succeeds");

    assert_eq!(
        rows_after(&target, 6).await,
        [
            row(7, "started", 2, &format!("DROP TABLE {data}.b")),
            row(8, "finished", 2, ""),
            row(9, "reverted", 0, ""),
        ]
    );
    assert!(!target.has_table(data, "a").await);
    assert!(!target.has_table(data, "b").await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_resolve_that_the_core_refuses_writes_no_row_and_releases_the_lock() {
    let target = Target::new().await;

    let error = housemartin::runner!(target.client.clone(), target.source(&[]))
        .resolve(
            StatementToResolve {
                version: 1,
                section: Section::Up,
                position: 1,
            },
            Resolution::Ran,
        )
        .await
        .expect_err("the ledger holds no statement");

    let refusal = ResolveError::StatementNotResolvable {
        version: 1,
        section: Section::Up,
        position: 1,
    };
    assert_eq!(error.kind(), "statement-not-resolvable");
    assert_eq!(error.to_string(), refusal.to_string());
    assert_eq!(error, RunError::Resolve(refusal));
    assert!(target.has_table(&target.ledger, "ledger").await);
    assert!(target.rows().await.is_empty());
    assert!(!target.has_lock().await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_resolve_on_a_locked_target_is_refused_and_changes_nothing() {
    let target = Target::new().await;
    let ledger = &target.ledger;
    // The lock of another run, taken by hand.
    let comment = r#"{"user":"someone","since":"2026-01-02 03:04:05.006","build":"another 1.0","label":"by hand"}"#;
    target.execute(&format!("CREATE DATABASE {ledger}")).await;
    target
        .execute(&format!(
            "CREATE TABLE {ledger}.lock (held UInt8) ENGINE = Null COMMENT '{comment}'"
        ))
        .await;

    let error = housemartin::runner!(target.client.clone(), target.source(&[]))
        .resolve(
            StatementToResolve {
                version: 1,
                section: Section::Up,
                position: 1,
            },
            Resolution::Ran,
        )
        .await
        .expect_err("the target is locked");

    assert_eq!(error.kind(), "locked");
    assert_eq!(
        error,
        RunError::Locked {
            database: ledger.clone(),
            holder: LockHolder {
                user: "someone".into(),
                since: "2026-01-02 03:04:05.006".into(),
                build: "another 1.0".into(),
                label: "by hand".into(),
            },
        }
    );
    assert!(!target.has_table(ledger, "ledger").await);
    let kept: String = target
        .value(&format!(
            "SELECT comment FROM system.tables WHERE database = '{ledger}' AND name = 'lock'"
        ))
        .await;
    assert_eq!(kept, comment);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_resolved_row_that_cannot_be_written_ends_the_resolve_and_releases_the_lock() {
    let target = Target::new().await;
    let files = [(
        "0001_first.sql",
        format!(
            "{};\n-- housemartin:irreversible\n",
            into_a_missing_table(&target)
        ),
    )];
    refuse_rows_of_kind(&target, "resolved").await;
    failed_up(&target, &files).await;
    let before = target.rows().await;

    let error = housemartin::runner!(target.client.clone(), target.source(&files))
        .resolve(
            StatementToResolve {
                version: 1,
                section: Section::Up,
                position: 1,
            },
            Resolution::NotRun,
        )
        .await
        .expect_err("the server refuses the row");

    assert_eq!(error.kind(), "request-failed");
    let RunError::RequestFailed { error: request, .. } = &error else {
        panic!("expected a failed request, got {error:?}");
    };
    assert_eq!(request.error_code, 469);
    assert_eq!(target.rows().await, before);
    assert!(!target.has_lock().await);
}
