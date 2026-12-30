//! An `unlock` against a real server: what it clears, the row that it writes, and what it refuses.
//! The test itself plays the dead run, whose lock it takes by hand.

use housemartin::{LedgerError, LedgerState, LockHolder, RunError, Runner, UpCommand};

use super::failure::{one_table, refuse_rows_of_kind};
use crate::relay::Pause;
use crate::stored_row::{StoredRow, row};
use crate::target::{DatabaseUser, LOCK_BY_HAND, Target, holder_by_hand};

/// A runner with a build and a label of its own, so that its row can be told from the rows of the
/// runs around it.
fn unlocker(target: &Target) -> Runner {
    Runner::new(target.client.clone(), target.source(&[]), "the unlocker")
        .with_label("cleared by a person")
}

/// The whole row that [`unlocker`] writes when it clears the lock taken by hand.
async fn unlocked_row(target: &Target, seq: u64) -> StoredRow {
    let run = target
        .written_by("the unlocker", "cleared by a person")
        .await;
    StoredRow {
        message: LOCK_BY_HAND.into(),
        ..run.row(seq, "unlocked", 0, "")
    }
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn an_unlock_clears_a_stale_lock_and_the_next_up_runs() {
    let target = Target::new().await;
    let (create, files) = one_table(&target);
    target.lock_by_hand(LOCK_BY_HAND).await;
    let runner = housemartin::runner!(target.client.clone(), target.source(&files));
    let refused = runner
        .up(UpCommand::All)
        .await
        .expect_err("the target is locked");
    let RunError::Locked { holder, .. } = refused else {
        panic!("expected a lock, got {refused:?}");
    };

    unlocker(&target)
        .unlock(&holder)
        .await
        .expect("the lock can be cleared");

    assert_eq!(target.rows().await, [unlocked_row(&target, 1).await]);
    assert!(!target.has_lock().await);
    let no_row = LedgerState::read(Vec::new()).expect("a ledger with no row is read");
    assert_eq!(target.state().await, no_row);

    runner
        .up(UpCommand::All)
        .await
        .expect("the lock is cleared, so the up runs");
    assert_eq!(
        target.rows_after(1).await,
        [
            row(2, "started", 1, &create),
            row(3, "finished", 1, ""),
            row(4, "applied", 0, ""),
        ]
    );
    assert!(target.has_table(&target.data, "t").await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn concurrent_unlocks_record_one_row() {
    let target = Target::new().await;
    target.lock_by_hand(LOCK_BY_HAND).await;
    let runner = unlocker(&target);
    let held = holder_by_hand();
    Pause::Before(|sql| sql.starts_with("REPLACE TABLE"))
        .during(
            async |client| {
                Runner::new(client, target.source(&[]), "the unlocker")
                    .with_label("cleared by a person")
                    .unlock(&held)
                    .await
            },
            async || {
                let other = runner
                    .unlock(&held)
                    .await
                    .expect_err("the takeover is in progress");
                assert_eq!(other.kind(), "lock-guarded");
                assert_eq!(target.lock_comment().await, LOCK_BY_HAND);
            },
        )
        .await
        .expect("one operator clears the lock");
    assert_eq!(target.rows().await, [unlocked_row(&target, 1).await]);
    let status = runner.status().await.expect("readable ledger");
    assert!(status.lock_holder().is_none());
    let (_, files) = one_table(&target);
    target.up(&files).await;
    let rows = target.rows().await;
    assert_eq!(
        rows.iter().map(|row| row.seq).collect::<Vec<_>>(),
        [1, 2, 3, 4]
    );
    runner.status().await.expect("unique sequence numbers");
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn while_an_unlock_writes_its_row_the_lock_names_its_own_run() {
    let target = Target::new().await;
    let ledger = &target.ledger;
    let (_, files) = one_table(&target);
    target.up(&files).await;
    let before = target.state().await;
    // The server now takes a second to write one row, so the test can look at the lock of the
    // unlock while the unlock holds it.
    target
        .execute(&format!(
            "ALTER TABLE {ledger}.ledger ADD CONSTRAINT slow CHECK sleepEachRow(1) = 0"
        ))
        .await;
    target.lock_by_hand(LOCK_BY_HAND).await;
    let clearing = unlocker(&target);

    let unlocking = tokio::spawn(async move { clearing.unlock(&holder_by_hand()).await });
    let lock_of_the_unlock = format!(
        "SELECT count() FROM system.tables \
         WHERE database = '{ledger}' AND name = 'lock' AND position(comment, 'the unlocker') > 0"
    );
    target.wait_for(&unlocking, &lock_of_the_unlock).await;
    let error = housemartin::runner!(target.client.clone(), target.source(&files))
        .up(UpCommand::All)
        .await
        .expect_err("the unlock holds the lock");

    assert_eq!(error.kind(), "locked");
    let RunError::Locked {
        guarded: true,
        holder,
        ..
    } = error
    else {
        panic!("expected a lock, got {error:?}");
    };
    assert_eq!(holder.build, "the unlocker");
    assert_eq!(holder.label, "cleared by a person");
    let user: String = target.value("SELECT currentUser()").await;
    assert_eq!(holder.user, user);
    // As in `2026-12-22 20:16:57.448`.
    assert_eq!(holder.since.len(), 23, "{}", holder.since);
    unlocking
        .await
        .expect("the unlock does not panic")
        .expect("the unlock succeeds");
    assert!(!target.has_lock().await);
    assert_eq!(target.rows().await[3..], [unlocked_row(&target, 4).await]);
    assert_eq!(target.state().await, before);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn an_unlock_that_names_another_lock_is_refused_and_changes_nothing() {
    let target = Target::new().await;
    let ledger = &target.ledger;
    target.lock_by_hand(LOCK_BY_HAND).await;
    let runner = housemartin::runner!(target.client.clone(), target.source(&[]));
    let held = holder_by_hand();
    let named = [
        LockHolder {
            id: "f5110000000000000000000000000000".into(),
            ..held.clone()
        },
        LockHolder {
            user: "another".into(),
            ..held.clone()
        },
        LockHolder {
            since: "2026-01-02 03:04:05.007".into(),
            ..held.clone()
        },
        LockHolder {
            build: "another 1.1".into(),
            ..held.clone()
        },
        LockHolder {
            label: String::new(),
            ..held.clone()
        },
    ];

    for holder in &named {
        let error = runner
            .unlock(holder)
            .await
            .expect_err("the lock is not the one that was named");

        assert_eq!(error.kind(), "lock-differs");
        assert_eq!(
            error,
            RunError::LockDiffers {
                database: ledger.clone(),
                holder: Box::new(held.clone()),
            }
        );
        let message = error.to_string();
        for part in [
            "someone",
            "2026-01-02 03:04:05.006",
            "another 1.0",
            "by hand",
            "nothing was changed",
            "Check `status`",
            "verify who holds the lock",
        ] {
            assert!(message.contains(part), "{message:?} does not show {part:?}");
        }
    }

    assert_eq!(target.lock_comment().await, LOCK_BY_HAND);
    assert!(!target.has_table(ledger, "ledger").await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn an_unlock_of_a_target_with_no_lock_is_refused_and_creates_nothing() {
    let target = Target::new().await;
    let ledger = &target.ledger;

    let error = housemartin::runner!(target.client.clone(), target.source(&[]))
        .unlock(&holder_by_hand())
        .await
        .expect_err("the target has no lock");

    assert_eq!(error.kind(), "not-locked");
    assert_eq!(
        error,
        RunError::NotLocked {
            database: ledger.clone(),
        }
    );
    let message = error.to_string();
    assert!(
        message.contains("there is no lock to clear")
            && message.contains(ledger.as_str())
            && message.contains("nothing was changed")
            && message.contains("the database user of that run"),
        "{message}"
    );
    let databases: u64 = target
        .value(&format!(
            "SELECT count() FROM system.databases WHERE name = '{ledger}'"
        ))
        .await;
    let tables: u64 = target
        .value(&format!(
            "SELECT count() FROM system.tables WHERE database = '{ledger}'"
        ))
        .await;
    assert_eq!((databases, tables), (0, 0));
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_legacy_lock_requires_safe_recovery() {
    let target = Target::new().await;
    let runner = unlocker(&target);
    let legacy = r#"{"user":"someone","since":"2026-01-02 03:04:05.006","build":"another 1.0","label":"by hand"}"#;
    let broken = |id: &str| LOCK_BY_HAND.replace(&holder_by_hand().id, id);
    let extra = LOCK_BY_HAND.replace('}', r#","other":1}"#);
    let held = holder_by_hand();
    let array = serde_json::to_string(&[held.id, held.user, held.since, held.build, held.label])
        .expect("an array of strings");
    for comment in [
        legacy,
        "unreadable",
        &extra,
        &array,
        &broken(""),
        &broken("1"),
        &broken(&"z".repeat(32)),
        &broken(&"0".repeat(32)),
    ] {
        target.lock_by_hand(comment).await;
        let status = runner.status().await.expect("status can show an old lock");
        let held = status.lock_holder().expect("the lock is visible");
        if comment == legacy {
            assert_eq!(held.user, "someone");
        }
        assert!(held.id.is_empty(), "{comment}");
        let error = runner.unlock(held).await.expect_err("there is no lock ID");
        assert_eq!(error.kind(), "lock-not-identified");
        let up = runner.up(UpCommand::All).await;
        assert_eq!(up.expect_err("unidentified lock"), error);
        assert!(error.to_string().contains("README"));
        assert_eq!(target.lock_comment().await, comment);
        assert!(!target.has_table(&target.ledger, "ledger").await);
        target.drop_lock().await;
    }
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn visible_ledger_without_select_is_not_unlocked() {
    let target = Target::new().await;
    target.up(&[]).await;
    target.lock_by_hand(LOCK_BY_HAND).await;
    let user = DatabaseUser::of_a_run(&target).await;
    user.may_drop_the_lock(&target).await;
    let ledger = &target.ledger;
    let name = &user.name;
    let client = target.client.clone().with_user(name);
    let runner = housemartin::runner!(client.clone(), target.source(&[]));

    target
        .execute(&format!("REVOKE SELECT ON {ledger}.ledger FROM {name}"))
        .await;
    let visible = client
        .query("SELECT comment FROM system.tables WHERE database = ? AND name = 'ledger'")
        .bind(ledger)
        .fetch_one::<String>()
        .await
        .expect("the user can see the binding");
    assert!(!visible.is_empty());
    for grant in ["SELECT(seq)", "SELECT"] {
        let error = runner
            .unlock(&holder_by_hand())
            .await
            .expect_err("a full read is not allowed");
        assert_eq!(target.lock_comment().await, LOCK_BY_HAND);
        let RunError::RequestFailed {
            purpose: "read the ledger",
            error,
        } = error
        else {
            panic!("expected a denied read before takeover, got {error}");
        };
        assert_eq!(error.error_code, 497);
        assert!(target.rows().await.is_empty());
        target
            .execute(&format!("GRANT {grant} ON {ledger}.ledger TO {name}"))
            .await;
    }
    runner
        .unlock(&holder_by_hand())
        .await
        .expect("all required columns can be read");
    assert_eq!(target.kinds().await, ["unlocked"]);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn an_unlock_whose_row_cannot_be_written_clears_the_lock_and_says_so() {
    let target = Target::new().await;
    refuse_rows_of_kind(&target, "unlocked").await;
    target.lock_by_hand(LOCK_BY_HAND).await;

    let error = unlocker(&target)
        .unlock(&holder_by_hand())
        .await
        .expect_err("the server refuses the row");

    assert_eq!(error.kind(), "unlock-not-recorded");
    let RunError::UnlockNotRecorded {
        database,
        holder,
        error: failure,
    } = &error
    else {
        panic!("expected an unlock with no row, got {error:?}");
    };
    assert_eq!(
        (database, holder),
        (&target.ledger, &Box::new(holder_by_hand()))
    );
    let RunError::RequestFailed { error: request, .. } = failure.as_ref() else {
        panic!("expected a failed request, got {failure:?}");
    };
    assert_eq!(request.error_code, 469);
    let message = error.to_string();
    for part in [
        "is cleared",
        "someone",
        "2026-01-02 03:04:05.006",
        "another 1.0",
        "by hand",
        "may hold no row `unlocked`",
        "do not unlock it again",
        "could not write the row of the unlock",
    ] {
        assert!(message.contains(part), "{message:?} does not show {part:?}");
    }
    assert!(!message.contains("run the command again"), "{message}");
    assert!(message.ends_with(&request.message), "{message}");
    assert!(!target.has_lock().await);
    assert!(target.rows().await.is_empty());
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn an_unlock_on_a_ledger_that_the_core_refuses_clears_the_lock_and_writes_no_row() {
    let target = Target::new().await;
    let (_, files) = one_table(&target);
    target.up(&files).await;
    target
        .execute(&format!(
            "ALTER TABLE {}.ledger DELETE WHERE seq = 2",
            target.ledger
        ))
        .await;
    target.lock_by_hand(LOCK_BY_HAND).await;

    let error = unlocker(&target)
        .unlock(&holder_by_hand())
        .await
        .expect_err("a row is gone");

    let gap = LedgerError::SequenceNumberGap { missing: 2 };
    let message = error.to_string();
    assert!(message.ends_with(&gap.to_string()), "{message}");
    assert_eq!(
        error,
        RunError::UnlockNotRecorded {
            database: target.ledger.clone(),
            holder: Box::new(holder_by_hand()),
            error: Box::new(RunError::Ledger(gap)),
        }
    );
    assert_eq!(target.rows().await.len(), 2);
    assert!(!target.has_lock().await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn an_unlock_whose_own_lock_is_replaced_before_its_row_is_not_recorded() {
    let target = Target::new().await;
    let ledger = &target.ledger;
    let (_, files) = one_table(&target);
    target.up(&files).await;
    target.lock_by_hand(LOCK_BY_HAND).await;
    // The server now takes 0.9 s to read each of the three rows of the ledger, so the unlock is held
    // between its takeover and its first check. The server refuses a sleep of more than 3 s for one
    // block (checked on ClickHouse 27.1.1.785 on 24 December 2026).
    // One thread reads the parts of the table one after another, so the three sleeps add up.
    let slow = target
        .client
        .clone()
        .with_setting(
            "additional_table_filters",
            format!("{{'{ledger}.ledger':'sleepEachRow(0.9) = 0'}}"),
        )
        .with_setting("max_threads", "1");
    let clearing = Runner::new(slow, target.source(&[]), "the unlocker");

    let unlocking = tokio::spawn(async move { clearing.unlock(&holder_by_hand()).await });
    let lock_of_the_unlock = format!(
        "SELECT count() FROM system.tables \
         WHERE database = '{ledger}' AND name = 'lock' AND position(comment, 'the unlocker') > 0"
    );
    target.wait_for(&unlocking, &lock_of_the_unlock).await;
    let own = target.lock_holder().await;
    let since = "2026-01-02 03:04:05.007";
    let newer = LOCK_BY_HAND.replace(&holder_by_hand().since, since);
    target.replace_lock(&newer).await;
    let error = unlocking
        .await
        .expect("the unlock does not panic")
        .expect_err("the lock of the unlock is replaced");

    assert_eq!(error.kind(), "unlock-not-recorded");
    let lost = RunError::LockLost {
        database: ledger.clone(),
        holder: Box::new(own),
        found: Some(Box::new(LockHolder {
            since: since.into(),
            ..holder_by_hand()
        })),
        statement: None,
    };
    assert_eq!(
        error,
        RunError::UnlockNotRecorded {
            database: ledger.clone(),
            holder: Box::new(holder_by_hand()),
            error: Box::new(lost),
        }
    );
    let message = error.to_string();
    for part in [
        "do not unlock it again",
        "was cleared or replaced while the run was alive",
    ] {
        assert!(message.contains(part), "{message:?} does not show {part:?}");
    }
    assert!(!message.contains("run the command again"), "{message}");
    assert_eq!(target.rows().await.len(), 3);
    assert_eq!(target.lock_comment().await, newer);
}
