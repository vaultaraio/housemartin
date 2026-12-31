//! A refusal of the plan or of the ledger against a real server: the caller gets the core's own
//! error, and nothing changes.

use std::num::NonZeroU64;

use housemartin::{
    DownCommand, LedgerError, PlanError, Resolution, RunError, Runner, Section, StatementToResolve,
    UpCommand,
};

use crate::relay::Pause;
use crate::target::{DatabaseUser, Target, revision_of};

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

async fn table_columns(target: &Target) -> Vec<(String, String, String)> {
    target
        .client
        .query(
            "SELECT table, name, type FROM system.columns WHERE database = ? \
             ORDER BY table, position LIMIT 10 SETTINGS max_execution_time = 30, max_rows_to_read = 1000000",
        )
        .bind(&target.data)
        .fetch_all()
        .await
        .unwrap_or_else(|error| panic!("the test cannot read the columns: {error}"))
}

async fn write_and_read_trade(target: &Target) -> (u64, String) {
    let data = &target.data;
    target
        .execute(&format!(
            "INSERT INTO {data}.trades (id, venue) SETTINGS async_insert = 0 VALUES (1, 'XLON')"
        ))
        .await;
    target
        .value(&format!(
            "SELECT id, venue FROM {data}.trades WHERE id = 1 LIMIT 1 \
             SETTINGS max_execution_time = 30, max_rows_to_read = 1"
        ))
        .await
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn an_up_refuses_an_earlier_version_until_the_later_attempt_is_undone() {
    let target = Target::new().await;
    let runner = |target: &Target, source| {
        let client = target.client.clone().with_database(&target.data);
        housemartin::runner!(client, source)
            .with_ledger_database(&target.ledger)
            .expect("each target has its own ledger")
    };
    let settings = (
        "housemartin.toml",
        String::from("numbering = \"timestamp\"\n"),
    );
    let later = (
        "0020_later.sql",
        String::from(
            "CREATE TABLE IF NOT EXISTS trades (id UInt64) ENGINE = MergeTree ORDER BY id;\n\
             ALTER TABLE quotes ADD COLUMN note String;\n\
             -- housemartin:irreversible\n",
        ),
    );
    let first = runner(&target, target.source(&[settings.clone(), later.clone()]));
    let error = first
        .up(UpCommand::All)
        .await
        .expect_err("quotes is missing");
    assert!(matches!(
        error,
        RunError::StatementFailed {
            version: 20,
            section: Section::Up,
            position: 2,
            ..
        }
    ));
    let before = table_columns(&target).await;
    assert_eq!(before, [("trades".into(), "id".into(), "UInt64".into())]);
    let statement = |position| StatementToResolve {
        version: 20,
        section: Section::Up,
        position,
    };
    first
        .resolve(statement(2), Resolution::NotRun, revision_of(&first).await)
        .await
        .expect("the missing table was never altered");
    let rows = target.rows().await;

    let earlier = (
        "0010_earlier.sql",
        String::from(
            "CREATE TABLE IF NOT EXISTS trades (id UInt64, venue String) ENGINE = MergeTree ORDER BY id;\n\
             CREATE TABLE quotes (id UInt64) ENGINE = MergeTree ORDER BY id;\n\
             -- housemartin:irreversible\n",
        ),
    );
    let both = target.source(&[settings, earlier, later]);
    let retry = runner(&target, both.clone());
    let refusal = PlanError::PendingBelowApplied {
        version: 10,
        file: "0010_earlier.sql".into(),
        highest_applied: 20,
    };
    let status = retry.status().await.expect("status reads the target");
    assert_eq!(status.up_plan(), Err(&refusal));
    assert_eq!(
        status.listing().migrations()[0].reasons(),
        std::slice::from_ref(&refusal)
    );
    for command in [UpCommand::All, UpCommand::To(10)] {
        assert_eq!(
            retry.up(command).await,
            Err(RunError::Plan(refusal.clone()))
        );
        assert_eq!(target.rows().await, rows);
        assert_eq!(table_columns(&target).await, before);
        assert!(!target.has_lock().await);
    }

    target
        .execute(&format!("DROP TABLE {}.trades", target.data))
        .await;
    retry
        .resolve(statement(1), Resolution::NotRun, revision_of(&retry).await)
        .await
        .expect("the first statement was undone by hand");
    let recovered = retry
        .up(UpCommand::All)
        .await
        .expect("both versions can now run");
    let fresh = Target::new().await;
    let clean = runner(&fresh, both)
        .up(UpCommand::All)
        .await
        .expect("both versions run on an empty target");
    assert_eq!(recovered, clean);
    assert_eq!(table_columns(&target).await, table_columns(&fresh).await);
    let trade = write_and_read_trade(&target).await;
    assert_eq!(trade, (1, "XLON".into()));
    assert_eq!(trade, write_and_read_trade(&fresh).await);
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

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn an_account_with_no_right_to_read_the_clusters_is_held_to_how_the_ledger_was_made() {
    let target = Target::new().await;
    applied_once(&target).await;
    let account = DatabaseUser::of_a_run(&target).await;
    let client = target.client.clone().with_user(&account.name);
    let denied = client
        .query("SELECT count() FROM system.clusters")
        .fetch_one::<u64>()
        .await
        .expect_err("the account may not read the clusters")
        .to_string();
    assert!(denied.contains("Code: 497"), "{denied}");

    let up = housemartin::runner!(client, target.source(&[]))
        .with_cluster("default")
        .up(UpCommand::All)
        .await;

    let expected = RunError::ClusterDiffers {
        database: target.ledger.clone(),
        cluster: Some("default".into()),
        engine: "MergeTree".into(),
    };
    assert_eq!(up, Err(expected));
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_read_of_the_clusters_that_fails_for_another_reason_ends_the_command() {
    let target = Target::new().await;
    let source = target.source(&[]);

    let status = Pause::LoseAnswer(|sql| sql.contains("system.clusters"))
        .during(
            async |client| housemartin::runner!(client, source).status().await,
            async || {},
        )
        .await;

    let error = status.expect_err("the server's answer is lost");
    assert_eq!(error.kind(), "request-failed", "{error}");
}
