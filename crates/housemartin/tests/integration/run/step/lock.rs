//! The lock against a real server: a run that finds it changes nothing, and a run that took it
//! releases it or says that it could not.

use housemartin::{DownCommand, RunError, UpCommand};

use crate::target::{DatabaseUser, LOCK_BY_HAND, Target, holder_by_hand, macro_build};

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_run_refuses_a_target_whose_lock_was_taken_by_hand() {
    let target = Target::new().await;
    let ledger = &target.ledger;
    target.lock_by_hand(LOCK_BY_HAND).await;

    let error = housemartin::runner!(target.client.clone(), target.source(&[]))
        .up(UpCommand::All)
        .await
        .expect_err("the target is locked");

    assert_eq!(error.kind(), "locked");
    assert_eq!(
        error,
        RunError::Locked {
            database: ledger.clone(),
            holder: Box::new(holder_by_hand()),
        }
    );
    let message = error.to_string();
    for part in [
        "someone",
        "2026-01-02 03:04:05.006",
        "another 1.0",
        "by hand",
        "make sure that no run is alive",
        &format!("`{ledger}`"),
        "`unlock`, which takes these four values",
    ] {
        assert!(message.contains(part), "{message:?} does not show {part:?}");
    }
    assert!(!message.contains("DROP TABLE"), "{message}");
    assert!(!target.has_table(ledger, "ledger").await);
    assert_eq!(target.lock_comment().await, LOCK_BY_HAND);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_second_run_is_refused_while_the_first_holds_the_lock() {
    let target = Target::new().await;
    let source = target.source(&[(
        "0001_slow.sql",
        String::from("SELECT sleep(1);\n-- housemartin:irreversible\n"),
    )]);
    let label = r#"it's a "label" with a \ and an é"#;
    let first = housemartin::runner!(target.client.clone(), source.clone()).with_label(label);
    let second = housemartin::Runner::new(target.client.clone(), source, "the second");

    let running = tokio::spawn(async move { first.up(UpCommand::All).await });
    let lock_exists = format!(
        "SELECT count() FROM system.tables WHERE database = '{}' AND name = 'lock'",
        target.ledger
    );
    target.wait_for(&running, &lock_exists).await;
    let error = second
        .up(UpCommand::All)
        .await
        .expect_err("the first run holds the lock");

    assert_eq!(error.kind(), "locked");
    let RunError::Locked { holder, .. } = error else {
        panic!("expected a lock, got {error:?}");
    };
    assert_eq!(holder.label, label);
    assert_eq!(
        holder.build,
        format!("housemartin {}", env!("CARGO_PKG_VERSION"))
    );
    let user: String = target.value("SELECT currentUser()").await;
    assert_eq!(holder.user, user);
    // As in `2026-12-22 20:16:57.448`.
    assert_eq!(holder.since.len(), 23, "{}", holder.since);
    running
        .await
        .expect("the first run does not panic")
        .expect("the first run succeeds");
    assert!(!target.has_lock().await);
    let rows = target.rows().await;
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().all(|row| row.label == label));
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_lock_that_cannot_be_taken_for_another_reason_gives_the_servers_answer() {
    let target = Target::new().await;
    // No table can be created in a database of this engine.
    target
        .execute(&format!(
            "CREATE DATABASE {} ENGINE = Dictionary",
            target.ledger
        ))
        .await;

    let error = housemartin::runner!(target.client.clone(), target.source(&[]))
        .up(UpCommand::All)
        .await
        .expect_err("the lock cannot be created");

    assert_eq!(error.kind(), "request-failed");
    let RunError::RequestFailed { error: request, .. } = &error else {
        panic!("expected a failed request, got {error:?}");
    };
    assert_eq!(request.error_code, 48);
    let message = error.to_string();
    assert!(
        message.starts_with("could not take the lock")
            && !message.contains("run the command again")
            && message.contains("status")
            && message.ends_with(&request.message),
        "{message}"
    );
    assert!(!target.has_lock().await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_lock_that_cannot_be_released_fails_the_run() {
    let target = Target::new().await;
    target
        .execute(&format!("CREATE DATABASE {}", target.ledger))
        .await;
    // This user may read and write all that a run does, and may not drop the lock.
    let user = DatabaseUser::of_a_run(&target).await;
    let source = target.source(&[(
        "0001_first.sql",
        String::from("SELECT 1;\n-- housemartin:irreversible\n"),
    )]);
    let runner = housemartin::runner!(target.client.clone().with_user(&user.name), source);

    let error = runner
        .up(UpCommand::All)
        .await
        .expect_err("the user may not release the lock");

    assert_eq!(error.kind(), "lock-not-released");
    let RunError::LockNotReleased {
        holder,
        error: request,
        ..
    } = &error
    else {
        panic!("expected a lock that was not released, got {error:?}");
    };
    assert_eq!(request.error_code, 497);
    assert_eq!(
        (&holder.user, &holder.build, holder.label.as_str()),
        (&user.name, &macro_build(), "")
    );
    // As in `2026-12-22 20:16:57.448`.
    assert_eq!(holder.since.len(), 23, "{}", holder.since);
    let message = error.to_string();
    for part in [
        user.name.as_str(),
        &holder.since,
        &macro_build(),
        "label ``",
        "make sure that no run is alive",
        "`unlock`, which takes these four values",
    ] {
        assert!(message.contains(part), "{message:?} does not show {part:?}");
    }
    assert!(message.ends_with(&request.message), "{message}");
    // The server's text names the right that the user lacks, `DROP TABLE` (checked on ClickHouse
    // 27.1.1.785 on 24 December 2026), so only the text before it is checked.
    let own_text = message.trim_end_matches(&request.message);
    assert!(!own_text.contains("DROP TABLE"), "{message}");

    let left = target.lock_holder().await;
    assert_eq!(left, **holder);
    user.may_drop_the_lock(&target).await;
    runner
        .unlock(holder)
        .await
        .expect("the lock can be cleared");
    assert_eq!(
        target.kinds().await,
        ["started", "finished", "applied", "unlocked"]
    );
    assert!(!target.has_lock().await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_down_that_cannot_release_its_lock_reports_every_reversion() {
    let target = Target::new().await;
    let migration = || String::from("SELECT 1;\n-- housemartin:down\nSELECT 2;\n");
    target
        .up(&[
            ("0001_first.sql", migration()),
            ("0002_second.sql", migration()),
        ])
        .await;
    let user = DatabaseUser::of_a_run(&target).await;
    let runner = housemartin::runner!(
        target.client.clone().with_user(&user.name),
        target.source(&[])
    );

    let error = runner
        .down(DownCommand::To(0))
        .await
        .expect_err("the user cannot drop the lock");

    assert_eq!(error.kind(), "lock-not-released");
    let message = error.to_string();
    assert!(
        message.contains("confirmed reverted versions [2, 1] (2 of 2)"),
        "{message}"
    );
    assert!(
        message.contains("down is complete") && message.contains("status"),
        "{message}"
    );
    assert!(!message.contains("--dry-run") && !message.contains("run the command again"));
    let RunError::DownInterrupted {
        version_to_keep: 0,
        error,
        ..
    } = error
    else {
        panic!("expected the completed down, got {message}");
    };
    let RunError::LockNotReleased {
        holder,
        error: request,
        ..
    } = *error
    else {
        panic!("expected a failed release, got {message}");
    };
    assert_eq!(request.error_code, 497);
    assert_eq!(target.lock_holder().await, *holder);
    assert_eq!(
        &target.kinds().await[6..],
        [
            "started", "finished", "reverted", "started", "finished", "reverted"
        ]
    );
}
