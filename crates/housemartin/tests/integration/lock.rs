//! The lock against a real server: a run that finds it changes nothing, and a run that took it
//! releases it or says that it could not.

use housemartin::{LockHolder, RunError, UpCommand};

use super::target::Target;

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_run_refuses_a_target_whose_lock_was_taken_by_hand() {
    let target = Target::new().await;
    let ledger = &target.ledger;
    let comment = r#"{"user":"someone","since":"2026-01-02 03:04:05.006","build":"another 1.0","label":"by hand"}"#;
    target.execute(&format!("CREATE DATABASE {ledger}")).await;
    target
        .execute(&format!(
            "CREATE TABLE {ledger}.lock (held UInt8) ENGINE = Null COMMENT '{comment}'"
        ))
        .await;

    let error = housemartin::runner!(target.client.clone(), target.source(&[]))
        .up(UpCommand::All)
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
    let message = error.to_string();
    for part in [
        "someone",
        "2026-01-02 03:04:05.006",
        "another 1.0",
        "by hand",
        "make sure that no run is alive",
        &format!("DROP TABLE `{ledger}`.`lock`"),
    ] {
        assert!(message.contains(part), "{message:?} does not show {part:?}");
    }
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
            && message.contains("run the command again")
            && message.ends_with(&request.message),
        "{message}"
    );
    assert!(!target.has_lock().await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_lock_that_cannot_be_released_fails_the_run() {
    let target = Target::new().await;
    let source = target.source(&[(
        "0001_drops_the_lock.sql",
        format!(
            "DROP TABLE {}.lock;\n-- housemartin:irreversible\n",
            target.ledger
        ),
    )]);

    let error = housemartin::runner!(target.client.clone(), source)
        .up(UpCommand::All)
        .await
        .expect_err("the lock is gone before the run releases it");

    assert_eq!(error.kind(), "lock-not-released");
    let RunError::LockNotReleased { error: request, .. } = &error else {
        panic!("expected a lock that was not released, got {error:?}");
    };
    assert_eq!(request.error_code, 60);
    let message = error.to_string();
    assert!(
        message.contains("make sure that no run is alive")
            && message.contains(&format!("DROP TABLE `{}`.`lock`", target.ledger)),
        "{message}"
    );
    let kinds: Vec<String> = target
        .rows()
        .await
        .into_iter()
        .map(|row| row.kind)
        .collect();
    assert_eq!(kinds, ["started", "finished", "applied"]);
}
