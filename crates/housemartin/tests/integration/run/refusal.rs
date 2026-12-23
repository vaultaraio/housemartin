//! A refusal of the plan or of the ledger against a real server: the caller gets the core's own
//! error, and nothing changes.

use std::num::NonZeroU64;

use housemartin::{DownCommand, LedgerError, PlanError, RunError, Runner, UpCommand};

use crate::target::Target;

/// Applies one irreversible migration and returns the runner that did it.
async fn applied_once(target: &Target) -> Runner {
    let source = target.source(&[(
        "0001_first.sql",
        String::from("SELECT 1;\n-- housemartin:irreversible\n"),
    )]);
    let runner = housemartin::runner!(target.client.clone(), source);
    runner
        .up(UpCommand::All)
        .await
        .unwrap_or_else(|error| panic!("the first up fails: {error}"));
    runner
}

/// Checks that the run was refused with this error and left the three rows of the first up.
async fn assert_refused(target: &Target, error: RunError, expected: RunError, kind: &str) {
    assert_eq!(error.kind(), kind);
    assert_eq!(error, expected);
    assert_eq!(target.rows().await.len(), 3);
    assert!(!target.has_lock().await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn an_up_refuses_a_changed_file_of_an_applied_migration() {
    let target = Target::new().await;
    applied_once(&target).await;
    let changed = target.source(&[(
        "0001_first.sql",
        String::from("SELECT 2;\n-- housemartin:irreversible\n"),
    )]);

    let error = housemartin::runner!(target.client.clone(), changed)
        .up(UpCommand::All)
        .await
        .expect_err("the file changed");

    let cores = PlanError::AppliedMigrationChanged {
        version: 1,
        file: "0001_first.sql".into(),
    };
    assert_eq!(error.to_string(), cores.to_string());
    let kind = "applied-migration-changed";
    assert_refused(&target, error, RunError::Plan(cores), kind).await;
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_down_refuses_to_pass_an_irreversible_migration() {
    let target = Target::new().await;
    let runner = applied_once(&target).await;

    let error = runner
        .down(DownCommand::Count(NonZeroU64::MIN))
        .await
        .expect_err("the migration is irreversible");

    let expected = RunError::Plan(PlanError::IrreversibleMigration { version: 1 });
    assert_refused(&target, error, expected, "irreversible-migration").await;
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_ledger_with_a_gap_is_refused() {
    let target = Target::new().await;
    let runner = applied_once(&target).await;
    target
        .execute(&format!(
            "ALTER TABLE {}.ledger DELETE WHERE seq = 2",
            target.ledger
        ))
        .await;

    let error = runner.up(UpCommand::All).await.expect_err("a row is gone");

    assert_eq!(error.kind(), "sequence-number-gap");
    assert_eq!(
        error,
        RunError::Ledger(LedgerError::SequenceNumberGap { missing: 2 })
    );
    assert_eq!(target.rows().await.len(), 2);
    assert!(!target.has_lock().await);
}
