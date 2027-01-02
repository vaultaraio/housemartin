//! An adopt against a real server: what it records without running anything, and when it is
//! refused.

use std::num::NonZeroU64;

use housemartin::{
    DownCommand, ListedState, PlanError, Resolution, RunError, Section, Source, StatementToResolve,
    UpCommand,
};

use super::failure::{failed_up, into_a_missing_table, one_table};
use crate::target::{LOCK_BY_HAND, Target, holder_by_hand, macro_build};

/// A migration that creates the table of this name in the data database, and drops it in its down.
pub(super) fn table_with_a_down(target: &Target, table: &str) -> String {
    let data = &target.data;
    format!(
        "CREATE TABLE {data}.{table} (id UInt64) ENGINE = MergeTree ORDER BY id;\n\
         -- housemartin:down\nDROP TABLE {data}.{table};\n"
    )
}

/// The checksum of the migration at this place in the source, as a row holds it.
fn checksum(source: &Source, place: usize) -> String {
    source.migrations()[place].checksum().to_string()
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn an_adopt_records_migrations_as_applied_and_sends_none_of_their_statements() {
    let target = Target::new().await;
    let data = &target.data;
    // The server cannot parse the up of the second migration, so not even a parse request holds it.
    let unparsable = format!("THIS IS NOT SQL;\n-- housemartin:down\nDROP TABLE {data}.second;\n");
    let source = target.source(&[
        ("0001_first.sql", table_with_a_down(&target, "first")),
        ("0002_second.sql", unparsable),
        ("0003_third.sql", table_with_a_down(&target, "third")),
    ]);
    let runner =
        housemartin::runner!(target.client.clone(), source.clone()).with_label("took over");

    let plan = runner.adopt(2).await.expect("the adopt succeeds");

    assert_eq!(plan.migrations().len(), 2);
    assert!(!target.has_table(data, "first").await);
    let written = target.written_by(macro_build(), "took over").await;
    let adopted = |seq, name, place, table| {
        let mut row = written.row(seq, "adopted", seq, name);
        row.checksum = checksum(&source, place);
        row.down = vec![format!("DROP TABLE {data}.{table}")];
        row
    };
    assert_eq!(
        target.rows().await,
        [
            adopted(1, "first", 0, "first"),
            adopted(2, "second", 1, "second")
        ]
    );
    let status = runner.status().await.expect("the status succeeds");
    let states: Vec<ListedState> = status
        .listing()
        .migrations()
        .iter()
        .map(|migration| migration.state())
        .collect();
    assert_eq!(
        states,
        [
            ListedState::Applied,
            ListedState::Applied,
            ListedState::Pending
        ]
    );
    let history = runner.history().await.expect("the history succeeds");
    let kinds: Vec<&str> = history
        .rows
        .iter()
        .map(|row| row.row.kind.as_str())
        .collect();
    assert_eq!(kinds, ["adopted", "adopted"]);

    let applied = runner.up(UpCommand::All).await.expect("the up succeeds");

    let versions: Vec<u64> = applied
        .migrations()
        .iter()
        .map(|migration| migration.version().get())
        .collect();
    assert_eq!(versions, [3]);
    assert!(target.has_table(data, "third").await);
    assert!(!target.has_table(data, "first").await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_down_after_an_adopt_sends_the_stored_down() {
    let target = Target::new().await;
    let data = &target.data;
    // The table is there before the adopt, as on a target that already holds the result.
    target
        .execute(&format!(
            "CREATE TABLE {data}.first (id UInt64) ENGINE = MergeTree ORDER BY id"
        ))
        .await;
    let source = target.source(&[("0001_first.sql", table_with_a_down(&target, "first"))]);
    let runner = housemartin::runner!(target.client.clone(), source);
    runner.adopt(1).await.expect("the adopt succeeds");

    runner
        .down(DownCommand::Count(NonZeroU64::MIN))
        .await
        .expect("the down succeeds");

    assert!(!target.has_table(data, "first").await);
    assert_eq!(
        target.kinds().await,
        ["adopted", "started", "finished", "reverted"]
    );
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_dry_run_of_an_adopt_returns_the_plan_of_the_adopt_and_creates_nothing() {
    let target = Target::new().await;
    let source = target.source(&[
        ("0001_first.sql", table_with_a_down(&target, "first")),
        ("0002_second.sql", table_with_a_down(&target, "second")),
    ]);
    let runner = housemartin::runner!(target.client.clone(), source);

    let dry = runner.dry_run_adopt(2).await.expect("the dry run succeeds");

    assert!(!target.has_database(&target.ledger).await);
    assert!(!target.has_table(&target.data, "first").await);
    assert!(!target.has_table(&target.data, "second").await);

    let plan = runner.adopt(2).await.expect("the adopt succeeds");

    assert_eq!(dry, plan);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn an_adopt_that_the_plan_refuses_changes_nothing() {
    let target = Target::new().await;
    let (create, _) = one_table(&target);
    let fails = into_a_missing_table(&target);
    let files = [(
        "0001_first.sql",
        format!("{create};\n{fails};\n-- housemartin:irreversible\n"),
    )];
    failed_up(&target, &files).await;
    let runner = housemartin::runner!(target.client.clone(), target.source(&files));
    let second = StatementToResolve {
        version: 1,
        section: Section::Up,
        position: 2,
    };
    runner
        .resolve(second, Resolution::NotRun, target.revision().await)
        .await
        .expect("the statement can be resolved");
    let rows = target.rows().await;

    let error = runner.adopt(1).await.expect_err("the up stopped partway");

    assert_eq!(error.kind(), "migration-partly-applied");
    assert_eq!(
        error,
        RunError::Plan(PlanError::MigrationPartlyApplied { version: 1 })
    );
    assert_eq!(target.rows().await, rows);
    assert!(!target.has_lock().await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn an_adopt_is_refused_while_another_run_holds_the_lock() {
    let target = Target::new().await;
    target.lock_by_hand(LOCK_BY_HAND).await;
    let source = target.source(&[("0001_first.sql", table_with_a_down(&target, "first"))]);

    let error = housemartin::runner!(target.client.clone(), source)
        .adopt(1)
        .await
        .expect_err("another run holds the lock");

    assert_eq!(
        error,
        RunError::Locked {
            database: target.ledger.clone(),
            holder: Box::new(holder_by_hand()),
        }
    );
    assert!(!target.has_table(&target.ledger, "ledger").await);
    assert_eq!(target.lock_comment().await, LOCK_BY_HAND);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn an_adopt_whose_down_the_server_cannot_parse_is_refused_and_changes_nothing() {
    let target = Target::new().await;
    let text = String::from("SELECT 1;\n-- housemartin:down\nTHIS IS NOT SQL;\n");
    let source = target.source(&[("0001_first.sql", text)]);
    let runner = housemartin::runner!(target.client.clone(), source);

    let dry = runner
        .dry_run_adopt(1)
        .await
        .expect_err("the down does not parse");

    assert_eq!(dry.kind(), "statement-not-parsed");
    assert!(
        matches!(
            dry,
            RunError::StatementNotParsed {
                version: 1,
                section: Section::Down,
                position: 1,
                ..
            }
        ),
        "{dry:?}"
    );

    let adopt = runner.adopt(1).await.expect_err("the down does not parse");

    assert_eq!(dry, adopt);
    assert_eq!(target.rows().await, []);
    assert!(!target.has_lock().await);
}
