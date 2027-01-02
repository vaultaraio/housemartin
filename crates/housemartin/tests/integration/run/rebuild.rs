//! A rebuild against a real server: what it reverts and applies again, and when it changes
//! nothing.

use housemartin::{
    DownCommand, ListedState, Mark, Plan, PlanError, RunError, Runner, Section, Source, UpCommand,
};

use super::adopt::table_with_a_down;
use crate::target::{LOCK_BY_HAND, Target, holder_by_hand};

fn two_tables(target: &Target) -> Source {
    target.source(&[
        ("0001_first.sql", table_with_a_down(target, "first")),
        ("0002_second.sql", table_with_a_down(target, "second")),
    ])
}

/// Applies every migration of the source, marks the target as disposable and puts a row into the
/// table `first`, so that a test sees whether a rebuild reverted it.
async fn applied_with_data(target: &Target, source: Source) -> Runner {
    let runner = housemartin::runner!(target.client.clone(), source);
    runner
        .up(UpCommand::All)
        .await
        .unwrap_or_else(|error| panic!("the up fails: {error}"));
    runner
        .mark(Mark::Disposable)
        .await
        .unwrap_or_else(|error| panic!("the mark fails: {error}"));
    target
        .execute(&format!("INSERT INTO {}.first VALUES (1)", target.data))
        .await;
    runner
}

async fn rows_in_first(target: &Target) -> u64 {
    let count = format!("SELECT count() FROM {}.first", target.data);
    target.value(&count).await
}

/// Runs a rebuild that must be refused, and checks that it changed nothing and left no lock.
async fn refused_rebuild(target: &Target, runner: &Runner) -> RunError {
    let before = target.rows().await;
    let error = runner
        .rebuild()
        .await
        .err()
        .unwrap_or_else(|| panic!("the rebuild is not refused"));
    assert_eq!(target.rows().await, before);
    assert!(!target.has_lock().await);
    assert_eq!(rows_in_first(target).await, 1);
    error
}

fn versions(plan: &Plan) -> Vec<u64> {
    plan.migrations()
        .iter()
        .map(|migration| migration.version().get())
        .collect()
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_rebuild_reverts_every_migration_and_applies_each_again() {
    let target = Target::new().await;
    let runner = applied_with_data(&target, two_tables(&target)).await;
    let before = target.rows().await;

    let (down, up) = runner.rebuild().await.expect("the rebuild succeeds");

    assert_eq!(versions(&down), [2, 1]);
    assert_eq!(versions(&up), [1, 2]);
    assert_eq!(rows_in_first(&target).await, 0);
    let status = runner.status().await.expect("the status succeeds");
    assert!(status.ledger().is_disposable());
    let states: Vec<ListedState> = status
        .listing()
        .migrations()
        .iter()
        .map(|migration| migration.state())
        .collect();
    assert_eq!(states, [ListedState::Applied, ListedState::Applied]);
    let rows = target.rows().await;
    let (old, new) = rows.split_at(before.len());
    assert_eq!(old, before);
    let written: Vec<(&str, u64)> = new
        .iter()
        .map(|row| (row.kind.as_str(), row.version))
        .collect();
    let expected = [
        ("reverted", 2),
        ("reverted", 1),
        ("applied", 1),
        ("applied", 2),
    ]
    .map(|(kind, version)| [("started", version), ("finished", version), (kind, version)]);
    assert_eq!(written, expected.concat());
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_rebuild_of_a_protected_target_is_refused_and_changes_nothing() {
    let target = Target::new().await;
    let runner = applied_with_data(&target, two_tables(&target)).await;
    runner
        .mark(Mark::Protected)
        .await
        .expect("the mark succeeds");

    let error = refused_rebuild(&target, &runner).await;

    assert_eq!(error, RunError::Plan(PlanError::TargetProtected));
    assert_eq!(error.kind(), "target-protected");
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_rebuild_passes_an_irreversible_migration_that_a_down_refuses() {
    let target = Target::new().await;
    let backfill = format!(
        "INSERT INTO {}.first SELECT number FROM numbers(3);\n-- housemartin:irreversible\n",
        target.data
    );
    let source = target.source(&[
        ("0001_first.sql", table_with_a_down(&target, "first")),
        ("0002_backfill.sql", backfill),
    ]);
    let runner = applied_with_data(&target, source).await;
    assert_eq!(rows_in_first(&target).await, 4);
    let before = target.rows().await;

    let error = runner
        .down(DownCommand::To(0))
        .await
        .expect_err("the down is refused");
    let irreversible = PlanError::IrreversibleMigration { version: 2 };
    assert_eq!(error, RunError::Plan(irreversible));
    let (down, up) = runner.rebuild().await.expect("the rebuild succeeds");

    assert_eq!(versions(&down), [2, 1]);
    assert_eq!(versions(&up), [1, 2]);
    assert_eq!(rows_in_first(&target).await, 3);
    let rows = target.rows().await;
    let (old, new) = rows.split_at(before.len());
    assert_eq!(old, before);
    let written: Vec<(&str, u64, &str)> = new
        .iter()
        .map(|row| (row.kind.as_str(), row.version, row.section.as_str()))
        .collect();
    assert_eq!(
        written,
        [
            ("reverted", 2, ""),
            ("started", 1, "down"),
            ("finished", 1, "down"),
            ("reverted", 1, ""),
            ("started", 1, "up"),
            ("finished", 1, "up"),
            ("applied", 1, ""),
            ("started", 2, "up"),
            ("finished", 2, "up"),
            ("applied", 2, ""),
        ]
    );
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_statement_that_the_server_cannot_parse_refuses_a_rebuild_before_it_reverts() {
    let target = Target::new().await;
    applied_with_data(&target, two_tables(&target)).await;
    let edited = target.source(&[
        ("0001_first.sql", table_with_a_down(&target, "first")),
        (
            "0002_second.sql",
            String::from("SELEC 1;\n-- housemartin:irreversible\n"),
        ),
    ]);
    let runner = housemartin::runner!(target.client.clone(), edited);

    let error = refused_rebuild(&target, &runner).await;

    assert!(
        matches!(
            error,
            RunError::StatementNotParsed {
                version: 2,
                section: Section::Up,
                position: 1,
                ..
            }
        ),
        "{error:?}"
    );
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_rebuild_with_nothing_applied_applies_everything() {
    let target = Target::new().await;
    let runner = housemartin::runner!(target.client.clone(), two_tables(&target));
    runner
        .mark(Mark::Disposable)
        .await
        .expect("the mark succeeds");

    let (down, up) = runner.rebuild().await.expect("the rebuild succeeds");

    assert_eq!(versions(&down), [0_u64; 0]);
    assert_eq!(versions(&up), [1, 2]);
    assert!(target.has_table(&target.data, "first").await);
    assert!(target.has_table(&target.data, "second").await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_rebuild_is_refused_while_another_run_holds_the_lock() {
    let target = Target::new().await;
    let runner = applied_with_data(&target, two_tables(&target)).await;
    let before = target.rows().await;
    target.lock_by_hand(LOCK_BY_HAND).await;

    let error = runner
        .rebuild()
        .await
        .expect_err("another run holds the lock");

    assert_eq!(
        error,
        RunError::Locked {
            database: target.ledger.clone(),
            holder: Box::new(holder_by_hand()),
        }
    );
    assert_eq!(target.rows().await, before);
    assert_eq!(target.lock_comment().await, LOCK_BY_HAND);
    assert_eq!(rows_in_first(&target).await, 1);
}
