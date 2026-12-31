//! A `resolve` against a real server: the row that it writes, and what the next `up` or `down`
//! does because of it. The test itself plays the person who checks and changes the target.

use std::num::NonZeroU64;

use housemartin::{
    DownCommand, Resolution, ResolveError, RunError, Runner, Section, StatementToResolve,
};

use super::failure::{
    create_the_missing_table, failed_up, into_a_missing_table, one_table, refuse_rows_of_kind,
};
use crate::relay::Pause;
use crate::stored_row::{StoredRow, row};
use crate::target::{LOCK_BY_HAND, Target, holder_by_hand, macro_build};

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
        target.revision().await,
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
    target.up(&files).await;

    assert_eq!(
        target.rows_after(5).await,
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
            target.revision().await,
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

    target.up(&files).await;

    assert_eq!(
        target.rows_after(5).await,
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
    let reviewed = target.revision().await;
    for position in [1, 2] {
        let statement = StatementToResolve {
            version: 1,
            section: Section::Up,
            position,
        };
        if position == 2 {
            let before = target.rows().await;
            assert_eq!(
                runner
                    .resolve(statement, Resolution::NotRun, reviewed.clone())
                    .await,
                Err(RunError::LedgerChanged)
            );
            assert_eq!(target.rows().await, before);
        }
        runner
            .resolve(statement, Resolution::NotRun, target.revision().await)
            .await
            .expect("the statement can be resolved");
    }
    create_the_missing_table(&target).await;
    target.up(&files).await;

    assert_eq!(
        target.rows_after(6).await,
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
    target.up(&files).await;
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
            target.revision().await,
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
        target.rows_after(6).await,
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
    target.up(&[]).await;
    let error = housemartin::runner!(target.client.clone(), target.source(&[]))
        .resolve(first_insert(), Resolution::Ran, target.revision().await)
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
    target.up(&[]).await;
    // The lock of another run.
    target.lock_by_hand(LOCK_BY_HAND).await;

    let error = housemartin::runner!(target.client.clone(), target.source(&[]))
        .resolve(first_insert(), Resolution::Ran, target.revision().await)
        .await
        .expect_err("the target is locked");

    assert_eq!(error.kind(), "locked");
    assert_eq!(
        error,
        RunError::Locked {
            guarded: false,
            database: ledger.clone(),
            holder: Box::new(holder_by_hand()),
        }
    );
    assert!(target.rows().await.is_empty());
    assert_eq!(target.lock_comment().await, LOCK_BY_HAND);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_resolved_row_that_cannot_be_written_ends_the_resolve_and_releases_the_lock() {
    let target = Target::new().await;
    let insert = into_a_missing_table(&target);
    let files = [(
        "0001_first.sql",
        format!("{insert};\n-- housemartin:irreversible\n"),
    )];
    refuse_rows_of_kind(&target, "resolved").await;
    failed_up(&target, &files).await;
    let before = target.rows().await;

    let error = housemartin::runner!(target.client.clone(), target.source(&files))
        .resolve(first_insert(), Resolution::NotRun, target.revision().await)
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

fn first_insert() -> StatementToResolve {
    StatementToResolve {
        version: 1,
        section: Section::Up,
        position: 1,
    }
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_lost_finished_reply_cannot_turn_an_old_resolution_into_a_repair() {
    let target = Target::new().await;
    let insert = into_a_missing_table(&target);
    let files = [(
        "0001_first.sql",
        format!("{insert};\n-- housemartin:irreversible\n"),
    )];
    let runner = housemartin::runner!(target.client.clone(), target.source(&files));
    let statement = first_insert();
    failed_up(&target, &files).await;
    let reviewed = target.revision().await;
    runner
        .resolve(statement, Resolution::NotRun, reviewed.clone())
        .await
        .expect("the first insert failed");
    create_the_missing_table(&target).await;

    let error =
        Pause::LoseEveryAnswer(|body| body.contains("finished") || body.ends_with("WHERE seq = 5"))
            .during(
                async |client| {
                    housemartin::runner!(client, target.source(&files))
                        .up(housemartin::UpCommand::All)
                        .await
                },
                async || {},
            )
            .await
            .expect_err("the answer to row 5 was lost");
    assert_eq!(error.kind(), "outcome-not-written");
    let before = target.rows().await;
    assert_eq!(
        target.rows_after(3).await,
        [row(4, "started", 1, &insert), row(5, "finished", 1, "")]
    );
    let status = runner.status().await.expect("status");
    assert!(!status.is_guarded());
    assert!(status.lock_holder().is_none());
    assert_eq!(status.listing().migrations()[0].reasons(), &[]);
    assert_ne!(status.revision().expect("the current revision"), reviewed);
    assert_eq!(
        runner
            .resolve(statement, Resolution::NotRun, reviewed)
            .await,
        Err(RunError::LedgerChanged)
    );
    assert_eq!(target.rows().await, before);
    target.up(&files).await;
    assert_eq!(target.rows_after(5).await, [row(6, "applied", 0, "")]);
    assert_eq!(
        target
            .value::<u64>(&format!(
                "SELECT count() FROM {}.missing LIMIT 1",
                target.data
            ))
            .await,
        1
    );
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_replaced_ledger_rejects_the_reviewed_resolution() {
    let target = Target::new().await;
    let insert = into_a_missing_table(&target);
    let files = [(
        "0001_first.sql",
        format!("{insert};\n-- housemartin:irreversible\n"),
    )];
    failed_up(&target, &files).await;
    let database = &target.ledger;
    let statement = first_insert();
    let reviewed = target.revision().await;
    let before = target.rows().await;
    let runner = housemartin::runner!(target.client.clone(), target.source(&files));
    let paused = async |client, revision| {
        housemartin::runner!(client, target.source(&files))
            .resolve(statement, Resolution::NotRun, revision)
            .await
    };
    let unidentified = Pause::LoseAnswer(|sql| sql.contains("toString(uuid)"))
        .during(
            async |client| paused(client, reviewed.clone()).await,
            async || {},
        )
        .await;
    let error = unidentified.expect_err("the identity was not verified");
    assert_eq!(error, RunError::LedgerChanged);
    assert!(error.to_string().contains("could not be verified"));
    assert_eq!(target.rows().await, before);
    assert!(!target.has_lock().await);

    let replace = format!("EXCHANGE TABLES {database}.ledger AND {database}.copy");
    target
        .execute(&format!(
            "CREATE TABLE {database}.copy CLONE AS {database}.ledger"
        ))
        .await;
    target.execute(&replace).await;
    target.lock_by_hand(LOCK_BY_HAND).await;
    let error = runner
        .resolve(statement, Resolution::NotRun, reviewed.clone())
        .await
        .expect_err("identity changed before locking");
    assert_eq!(error.kind(), "ledger-changed");
    assert!(error.to_string().contains("status"));
    assert_eq!(target.lock_comment().await, LOCK_BY_HAND);
    target.drop_lock().await;
    assert_eq!(target.rows().await, before);

    let reviewed = target.revision().await;
    let taking_lock =
        || Pause::Before(|body| body.starts_with("CREATE TABLE") && body.contains(".lock "));
    let changed = taking_lock()
        .during(
            async |client| paused(client, reviewed).await,
            async || target.execute(&replace).await,
        )
        .await;
    assert_eq!(changed, Err(RunError::LedgerChanged));
    assert_eq!(target.rows().await, before);
    assert!(!target.has_lock().await);

    let reviewed = target.revision().await;
    let changed = taking_lock()
        .during(
            async |client| paused(client, reviewed.clone()).await,
            async || {
                runner
                    .resolve(statement, Resolution::NotRun, reviewed.clone())
                    .await
                    .expect("the first resolution succeeds");
            },
        )
        .await;
    assert_eq!(changed, Err(RunError::LedgerChanged));
    assert_eq!(target.kinds().await, ["started", "unknown", "resolved"]);
    assert!(!target.has_lock().await);

    let current = target.revision().await;
    target
        .execute(&format!("DROP TABLE {database}.ledger"))
        .await;
    assert_eq!(
        runner.resolve(statement, Resolution::Ran, current).await,
        Err(RunError::LedgerChanged)
    );
    assert!(!target.has_table(database, "ledger").await);
    assert!(!target.has_lock().await);
}
