//! A run that holds the lock and finds that it is no longer its own, or cannot find out: what it
//! still does, what it tells the caller and what a later command finds.

use housemartin::{
    PlanError, Resolution, RunError, Section, Source, StatementToResolve, UpCommand,
};
use tokio::sync::Notify;

use super::failure::one_table;
use crate::relay::Pause;
use crate::stored_row::row;
use crate::target::{DatabaseUser, LOCK_BY_HAND, Target, holder_by_hand, macro_build, revision_of};

fn creates_guard(sql: &str) -> bool {
    sql.starts_with("CREATE TABLE") && sql.contains(".lock_guard ")
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn delayed_unlock_leaves_the_successor() {
    let target = Target::new().await;
    target.lock_by_hand(LOCK_BY_HAND).await;
    let runner = housemartin::runner!(target.client.clone(), target.source(&[]));
    let cleared = Notify::new();
    let acquired = Notify::new();
    let checked = Notify::new();
    let delayed = async {
        let error = Pause::Before(creates_guard)
            .during(
                async |client| {
                    housemartin::runner!(client, target.source(&[]))
                        .unlock(&holder_by_hand())
                        .await
                },
                async || {
                    runner
                        .unlock(&holder_by_hand())
                        .await
                        .expect("the first unlock finishes");
                    cleared.notify_one();
                    acquired.notified().await;
                },
            )
            .await
            .expect_err("another run took the lock");
        assert_eq!(
            error,
            RunError::LockDiffers {
                database: target.ledger.clone(),
                holder: Box::new(target.lock_holder().await),
            }
        );
        checked.notify_one();
    };
    let successor = async {
        cleared.notified().await;
        let (_, files) = one_table(&target);
        Pause::Before(|sql| {
            sql.starts_with("CREATE TABLE IF NOT EXISTS") && sql.contains(".ledger ")
        })
        .during(
            async |client| {
                housemartin::runner!(client, target.source(&files))
                    .up(UpCommand::All)
                    .await
            },
            async || {
                let own = target.lock_holder().await;
                acquired.notify_one();
                checked.notified().await;
                assert_eq!(target.lock_holder().await, own);
                assert!(!target.has_table(&target.ledger, "lock_guard").await);
            },
        )
        .await
        .expect("the successor completes");
    };
    tokio::join!(delayed, successor);
    assert_eq!(
        target.kinds().await,
        ["unlocked", "started", "finished", "applied"]
    );
    assert!(!target.has_lock().await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn delayed_release_leaves_the_successor() {
    let target = Target::new().await;
    let runner = housemartin::runner!(target.client.clone(), target.source(&[]));
    let error = Pause::Before(creates_guard)
        .during(
            async |client| {
                housemartin::runner!(client, target.source(&[]))
                    .up(UpCommand::All)
                    .await
            },
            async || {
                let mut held = target.lock_holder().await;
                runner
                    .unlock(&held)
                    .await
                    .expect("the first lock is cleared");
                held.id = target.value("SELECT lower(hex(generateUUIDv4()))").await;
                target
                    .lock_by_hand(&serde_json::to_string(&held).expect("holder JSON"))
                    .await;
            },
        )
        .await
        .expect_err("the resumed run must leave the successor alone");
    let RunError::LockLost {
        holder,
        found: Some(found),
        ..
    } = error
    else {
        panic!("expected a lost lock, got {error}");
    };
    assert_eq!(target.lock_holder().await, *found);
    assert_ne!(found.id, holder.id);
    assert_eq!(
        *found,
        housemartin::LockHolder {
            id: found.id.clone(),
            ..*holder
        }
    );
    assert_eq!(target.kinds().await, ["unlocked"]);
    assert!(!target.has_table(&target.ledger, "lock_guard").await);

    // A stale operator can briefly hold the guard when the successor wants to release.
    target.drop_lock().await;
    let ledger = &target.ledger;
    let files = [(
        "0001_guard.sql",
        format!(
            "CREATE TABLE {ledger}.lock_guard (held UInt8) ENGINE = Null;\n-- housemartin:irreversible\n"
        ),
    )];
    Pause::After(|sql| creates_guard(sql) && sql.contains('`'))
        .during(
            async |client| {
                housemartin::runner!(client, target.source(&files))
                    .up(UpCommand::All)
                    .await
            },
            async || {
                assert!(target.has_lock().await);
                target
                    .execute(&format!("DROP TABLE {ledger}.lock_guard"))
                    .await;
            },
        )
        .await
        .expect("the guard was released after one confirmed conflict");
    assert!(!target.has_lock().await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_lock_that_is_gone_while_a_statement_runs_ends_the_run_with_the_statement_to_resolve() {
    let target = Target::new().await;
    let ledger = &target.ledger;
    // The statement drops the lock and then fails with code 60, because the second table does not
    // exist (checked on ClickHouse 27.1.1.785 on 24 December 2026).
    let drops = format!("DROP TABLE {ledger}.lock, {}.missing", target.data);
    let source = target.source(&[(
        "0001_first.sql",
        format!("{drops};\n-- housemartin:irreversible\n"),
    )]);

    let error = housemartin::runner!(target.client.clone(), source)
        .up(UpCommand::All)
        .await
        .expect_err("the lock is gone before the outcome is written");

    assert_eq!(error.kind(), "lock-lost");
    let RunError::LockLost {
        database,
        holder,
        found: None,
        statement: Some(statement),
    } = &error
    else {
        panic!("expected a lost lock with a statement, got {error:?}");
    };
    assert_eq!(database, ledger);
    let user: String = target.value("SELECT currentUser()").await;
    assert_eq!(
        (&holder.user, &holder.build, holder.label.as_str()),
        (&user, &macro_build(), "")
    );
    // As in `2026-12-22 20:16:57.448`.
    assert_eq!(holder.since.len(), 23, "{}", holder.since);
    let query_id = format!("{ledger}-1");
    assert_eq!(
        (
            statement.version,
            statement.name.as_str(),
            statement.section,
            statement.position,
            &statement.query_id,
        ),
        (1, "first", Section::Up, 1, &query_id)
    );
    let answer = statement.answer.as_ref().expect("the statement failed");
    assert_eq!(answer.error_code, 60);
    let message = error.to_string();
    for part in [
        &format!("`{ledger}`"),
        user.as_str(),
        &holder.since,
        &macro_build(),
        "cleared or replaced while the run was alive",
        "no lock is there now",
        "wrote nothing more to the ledger",
        &query_id,
        "statement 1 of the up of migration 1 (`first`)",
        "query has stopped",
        "the reviewed ledger revision and version 1, section up and position 1",
        "the statement request failed with ",
    ] {
        assert!(message.contains(part), "{message:?} does not show {part:?}");
    }
    assert!(message.ends_with(&answer.message), "{message}");
    assert_eq!(target.rows_after(0).await, [row(1, "started", 1, &drops)]);
    assert!(!target.has_lock().await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_lock_that_is_replaced_while_a_statement_runs_survives_and_the_statement_can_be_resolved()
{
    let target = Target::new().await;
    let ledger = &target.ledger;
    // One statement that puts the lock of another holder in the place of the run's own.
    let replaces =
        format!("REPLACE TABLE {ledger}.lock (held UInt8) ENGINE = Null COMMENT '{LOCK_BY_HAND}'");
    let source = target.source(&[(
        "0001_first.sql",
        format!("{replaces};\n-- housemartin:irreversible\n"),
    )]);
    let runner = housemartin::runner!(target.client.clone(), source);

    let error = runner
        .up(UpCommand::All)
        .await
        .expect_err("the lock is another one when the outcome is written");

    let RunError::LockLost {
        found: Some(found),
        statement: Some(statement),
        ..
    } = &error
    else {
        panic!("expected a replaced lock with a statement, got {error:?}");
    };
    assert_eq!(**found, holder_by_hand());
    assert_eq!(statement.answer, None);
    let message = error.to_string();
    for part in [
        "the lock that is there now says user `someone`, since 2026-01-02 03:04:05.006 UTC, build `another 1.0`, label `by hand`",
        "the server answered it with no error",
        "left alone any lock that is not its own",
    ] {
        assert!(message.contains(part), "{message:?} does not show {part:?}");
    }
    assert_eq!(target.lock_comment().await, LOCK_BY_HAND);
    let started = || row(1, "started", 1, &replaces);
    assert_eq!(target.rows_after(0).await, [started()]);
    // The core reads the ledger, so its sequence has no repeat and no gap.
    target.state().await;

    // The other holder releases its lock.
    target.drop_lock().await;
    let waiting = runner
        .up(UpCommand::All)
        .await
        .expect_err("the statement waits for a person");
    assert_eq!(
        waiting,
        RunError::Plan(PlanError::StatementWaitingForAPerson {
            version: 1,
            section: Section::Up,
            position: 1,
        })
    );
    let statement = StatementToResolve {
        version: 1,
        section: Section::Up,
        position: 1,
    };
    runner
        .resolve(statement, Resolution::Ran, revision_of(&runner).await)
        .await
        .expect("the statement can be resolved");
    runner
        .up(UpCommand::All)
        .await
        .expect("the next up goes on");
    assert_eq!(
        target.rows_after(0).await,
        [
            started(),
            row(2, "resolved", 1, ""),
            row(3, "applied", 0, "")
        ]
    );
    assert!(!target.has_lock().await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_lost_lock_met_before_a_started_row_writes_no_row_and_sends_no_statement() {
    let target = Target::new().await;
    let runner = housemartin::runner!(target.client.clone(), two_statements(&target));
    target.up(&[]).await;
    // The server will take 2 s to write the first outcome row of the run, and the run checks the
    // lock before it sends that row. So the test can drop the lock while the row is written, and
    // the run finds out at its next row.
    target.slow_rows_of_kind("finished").await;

    let running = tokio::spawn(async move { runner.up(UpCommand::All).await });
    target.wait_for_row(&running, "finished").await;
    target.drop_lock().await;
    let error = running
        .await
        .expect("the run does not panic")
        .expect_err("the lock is gone before the next row");

    let RunError::LockLost {
        found: None,
        statement: None,
        ..
    } = &error
    else {
        panic!("expected a lost lock with no statement, got {error:?}");
    };
    let message = error.to_string();
    for part in [
        "no lock is there now",
        "this run left no statement to resolve",
        "look at the target with `status`",
    ] {
        assert!(message.contains(part), "{message:?} does not show {part:?}");
    }
    assert_eq!(target.kinds().await, ["started", "finished"]);
    assert!(!target.has_table(&target.data, "t").await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_lost_lock_met_at_the_release_fails_a_run_whose_work_succeeded_and_drops_nothing() {
    let target = Target::new().await;
    let ledger = &target.ledger;
    let (_, files) = one_table(&target);
    let runner = housemartin::runner!(target.client.clone(), target.source(&files));
    target.up(&[]).await;
    // The server will take 2 s to write the last row of the run, and the run checks the lock before
    // it sends that row. So the test can replace the lock while the row is written, and the run
    // finds out at the release.
    target.slow_rows_of_kind("applied").await;

    let running = tokio::spawn(async move { runner.up(UpCommand::All).await });
    target.wait_for_row(&running, "applied").await;
    let own = target.lock_holder().await;
    target.replace_lock(LOCK_BY_HAND).await;
    let error = running
        .await
        .expect("the run does not panic")
        .expect_err("the lock is another one at the release");

    assert_eq!(
        error,
        RunError::LockLost {
            database: ledger.clone(),
            holder: Box::new(own),
            found: Some(Box::new(holder_by_hand())),
            statement: None,
        }
    );
    assert_eq!(target.kinds().await, ["started", "finished", "applied"]);
    assert!(target.has_table(&target.data, "t").await);
    assert_eq!(target.lock_comment().await, LOCK_BY_HAND);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_check_that_fails_ends_the_run_as_a_failure_of_the_step_that_it_guards() {
    let (outcome, finished, release) = tokio::join!(
        up_whose_check_fails_after(|sql| sql.ends_with("WHERE seq = 1")),
        up_whose_check_fails_after(|sql| sql.ends_with("WHERE seq = 2")),
        up_whose_check_fails_after(|sql| sql.ends_with("WHERE seq = 5")),
    );

    // The check before the outcome of the first statement failed.
    let (target, error) = outcome;
    let RunError::OutcomeNotWritten {
        position: 1,
        answer: None,
        error: request,
        ..
    } = &error
    else {
        panic!("expected an outcome that was not written, got {error:?}");
    };
    assert_eq!(request.error_code, 161);
    assert_eq!(target.kinds().await, ["started"]);

    // The check before the `started` row of the second statement failed. The error is the one of a
    // `started` row that cannot be written.
    let (target, error) = finished;
    let RunError::RequestFailed {
        purpose: "write that a statement is started",
        error: request,
    } = &error
    else {
        panic!("expected a `started` row that was not written, got {error:?}");
    };
    assert_eq!(request.error_code, 161);
    assert_eq!(target.kinds().await, ["started", "finished"]);
    assert!(!target.has_table(&target.data, "t").await);

    // The check before the release failed.
    let (target, error) = release;
    let RunError::LockNotReleased {
        holder,
        error: request,
        ..
    } = &error
    else {
        panic!("expected a lock that was not released, got {error:?}");
    };
    assert_eq!(request.error_code, 161);
    assert_eq!(target.rows().await.len(), 5);
    let left = target.lock_holder().await;
    assert_eq!(left, **holder);
}

/// Runs an up of two statements as a database user, and makes every read of the lock by that user
/// fail from the moment that the server has answered the read back of one row, which `read_back`
/// matches.
async fn up_whose_check_fails_after(read_back: fn(&str) -> bool) -> (Target, RunError) {
    let target = Target::new().await;
    target.up(&[]).await;
    let user = DatabaseUser::of_a_run(&target).await;
    user.may_drop_the_lock(&target).await;
    target
        .execute(&format!(
            "GRANT CREATE TABLE ON {}.* TO {}",
            target.data, user.name
        ))
        .await;

    let error = Pause::After(read_back)
        .during(
            async |client| {
                housemartin::runner!(client.with_user(&user.name), two_statements(&target))
                    .up(UpCommand::All)
                    .await
                    .err()
                    .unwrap_or_else(|| panic!("the run does not fail"))
            },
            async || {
                // The read of the lock reads more than one column, so the server now refuses it
                // with code 161, and it still takes each other request of the run (checked on
                // ClickHouse 27.1.1.785 on 24 December 2026).
                target
                    .execute(&format!(
                        "ALTER USER {} SETTINGS max_columns_to_read = 1",
                        user.name
                    ))
                    .await;
            },
        )
        .await;
    (target, error)
}

/// A source of one migration with two statements: `SELECT 1`, and one that creates the table `t` in
/// the data database.
fn two_statements(target: &Target) -> Source {
    let (create, _) = one_table(target);
    target.source(&[(
        "0001_first.sql",
        format!("SELECT 1;\n{create};\n-- housemartin:irreversible\n"),
    )])
}
