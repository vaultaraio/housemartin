//! A `down` against a real server. It sends the stored down, so it needs no migration file.

use std::num::NonZeroU64;

use housemartin::{
    DownCommand, PreparedDown, Resolution, RunError, Runner, Section, StatementToResolve, UpCommand,
};

use crate::target::{DatabaseUser, Target};

const LAST: DownCommand = DownCommand::Count(NonZeroU64::MIN);

fn trades(target: &Target) -> Runner {
    let client = target.client.clone().with_database(&target.data);
    let source = housemartin::source!("../../conformance/plan/up-some-applied/source");
    housemartin::runner!(client, source)
        .with_ledger_database(&target.ledger)
        .unwrap_or_else(|error| panic!("the test's ledger name was refused: {error}"))
}

async fn prepare_last(runner: &Runner) -> PreparedDown<'_> {
    runner
        .prepare_down(LAST)
        .await
        .unwrap_or_else(|error| panic!("cannot prepare the last migration's down: {error}"))
}

async fn assert_refused(target: &Target, prepared: PreparedDown<'_>) {
    let rows = target.rows().await;
    assert_eq!(prepared.execute().await, Err(RunError::DownChanged));
    assert_eq!(target.rows().await, rows);
    assert!(!target.has_lock().await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn an_up_or_resolution_invalidates_a_prepared_down() {
    let target = Target::new().await;
    let runner = trades(&target);
    runner
        .up(UpCommand::To(1))
        .await
        .expect("the first migration applies");
    let before_up = prepare_last(&runner).await;
    runner
        .up(UpCommand::All)
        .await
        .expect("the other two apply");
    assert_refused(&target, before_up).await;

    let before_resolve = prepare_last(&runner).await;
    let statement = StatementToResolve {
        version: 3,
        section: Section::Down,
        position: 1,
    };
    runner
        .resolve(statement, Resolution::NotRun)
        .await
        .expect("a stored down can be resolved");
    assert_refused(&target, before_resolve).await;

    let before_removal = prepare_last(&runner).await;
    runner
        .down(DownCommand::To(0))
        .await
        .expect("everything reverts");
    assert_refused(&target, before_removal).await;
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_changed_stored_down_invalidates_a_prepared_down() {
    let target = Target::new().await;
    let runner = trades(&target);
    runner.up(UpCommand::All).await.expect("the up succeeds");

    // A changed plan must be refused before the server tries to parse its new statement.
    for statement in ["ALTER TABLE trades DROP COLUMN note", "THIS IS NOT SQL"] {
        let prepared = prepare_last(&runner).await;
        target
            .client
            .query("ALTER TABLE ?.ledger UPDATE down = [?] WHERE seq = 9")
            .bind(housemartin::clickhouse::sql::Identifier(&target.ledger))
            .bind(statement)
            .with_setting("mutations_sync", "2")
            .execute()
            .await
            .expect("only the stored statement changes");
        assert_refused(&target, prepared).await;
    }

    let error = runner
        .prepare_down(LAST)
        .await
        .expect_err("a fresh preview must parse the new statement");
    assert!(matches!(error, RunError::StatementNotParsed { .. }));
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn reverting_then_applying_again_invalidates_a_prepared_down() {
    let target = Target::new().await;
    let runner = trades(&target);
    runner.up(UpCommand::All).await.expect("the up succeeds");
    let prepared = prepare_last(&runner).await;

    runner.down(LAST).await.expect("the down succeeds");
    runner
        .up(UpCommand::All)
        .await
        .expect("the up succeeds again");

    assert_eq!(
        &runner.dry_run_down(LAST).await.expect("a plan"),
        prepared.plan()
    );
    assert_refused(&target, prepared).await;
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn replacing_the_ledger_invalidates_a_prepared_down() {
    let target = Target::new().await;
    let runner = trades(&target);
    runner.up(UpCommand::All).await.expect("the up succeeds");
    let prepared = prepare_last(&runner).await;
    let rows = target.rows().await;

    let database = &target.ledger;
    target
        .execute(&format!(
            "CREATE TABLE {database}.copy CLONE AS {database}.ledger"
        ))
        .await;
    target
        .execute(&format!(
            "EXCHANGE TABLES {database}.ledger AND {database}.copy"
        ))
        .await;

    assert_eq!(target.rows().await, rows);
    assert_refused(&target, prepared).await;

    let prepared = prepare_last(&runner).await;
    target
        .execute(&format!("DROP TABLE {database}.ledger"))
        .await;
    assert_eq!(prepared.execute().await, Err(RunError::DownChanged));
    assert!(!target.has_table(database, "ledger").await);
    assert!(!target.has_lock().await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn changing_the_effective_database_invalidates_a_prepared_down() {
    let target = Target::new().await;
    trades(&target)
        .up(UpCommand::All)
        .await
        .expect("the up succeeds");
    let user = DatabaseUser::of_a_run(&target).await;
    user.may_drop_the_lock(&target).await;
    let set_default =
        |database: &str| format!("ALTER USER {} DEFAULT DATABASE {database}", user.name);
    target.execute(&set_default(&target.data)).await;
    let runner = housemartin::runner!(
        target.client.clone().with_user(&user.name),
        target.source(&[])
    );
    let prepared = prepare_last(&runner).await;

    target.execute(&set_default(&target.ledger)).await;

    assert_refused(&target, prepared).await;
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn preparing_a_down_is_read_only() {
    let target = Target::new().await;
    let runner = trades(&target);
    let empty = runner
        .prepare_down(DownCommand::To(0))
        .await
        .expect("nothing applied");
    assert!(empty.plan().migrations().is_empty());
    assert!(!target.has_database(&target.ledger).await);
    let expected = empty.plan().clone();
    assert_eq!(empty.execute().await, Ok(expected.clone()));
    assert!(!target.has_database(&target.ledger).await);

    let earlier = runner
        .prepare_down(DownCommand::To(0))
        .await
        .expect("nothing applied");
    runner.up(UpCommand::All).await.expect("the up succeeds");
    let rows = target.rows().await;
    assert_eq!(earlier.execute().await, Ok(expected));
    let prepared = prepare_last(&runner).await;
    let expected = runner.dry_run_down(LAST).await.expect("a plan");
    assert_eq!(prepared.plan(), &expected);
    assert_eq!(target.rows().await, rows);
    assert!(!target.has_lock().await);

    assert_eq!(prepared.execute().await, Ok(expected));
    assert_eq!(target.rows().await.len(), rows.len() + 3);
    assert!(!target.has_lock().await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn an_unverifiable_ledger_cannot_be_approved() {
    let target = Target::new().await;
    // Tables in an Ordinary database have a zero UUID on ClickHouse 27.1.1.785.
    target
        .execute(&format!(
            "CREATE DATABASE {} ENGINE = Ordinary SETTINGS allow_deprecated_database_ordinary = 1",
            target.ledger
        ))
        .await;
    let runner = trades(&target);
    runner.up(UpCommand::All).await.expect("the up succeeds");
    let rows = target.rows().await;
    runner
        .dry_run_down(LAST)
        .await
        .expect("a dry run only reads");

    let error = runner
        .prepare_down(LAST)
        .await
        .expect_err("no ledger identity");

    assert_eq!(error.kind(), "ledger-not-identified");
    assert!(error.to_string().contains(&target.ledger));
    assert_eq!(
        error,
        RunError::LedgerNotIdentified {
            database: target.ledger.clone(),
        }
    );
    assert_eq!(target.rows().await, rows);
    assert!(!target.has_lock().await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_down_sends_the_stored_down_and_records_every_row() {
    let target = Target::new().await;
    let data = &target.data;
    let migration = |table: &str| {
        format!(
            "CREATE TABLE {data}.{table} (id UInt64) ENGINE = MergeTree ORDER BY id;\n\
             -- housemartin:down\nDROP TABLE {data}.{table};\n"
        )
    };
    let source = target.source(&[
        ("0001_first.sql", migration("first")),
        ("0002_second.sql", migration("second")),
    ]);
    housemartin::runner!(target.client.clone(), source)
        .up(UpCommand::All)
        .await
        .expect("the up succeeds");
    let runner = Runner::new(
        target.client.clone(),
        target.source(&[]),
        "a build of its own",
    )
    .with_label("why the run was made");

    let plan = runner
        .down(DownCommand::Count(NonZeroU64::MIN))
        .await
        .expect("the down succeeds");

    assert_eq!(plan.migrations().len(), 1);
    let run = target
        .written_by("a build of its own", "why the run was made")
        .await;
    let drop = format!("DROP TABLE {data}.second");
    let row = |seq, kind| run.row(seq, kind, 2, "second");
    let expected = [
        row(7, "started").statement("down", 1, &drop),
        row(8, "finished").statement("down", 1, ""),
        row(9, "reverted"),
    ];
    assert_eq!(target.rows_without_times().await[6..], expected);
    assert!(target.has_table(data, "first").await);
    assert!(!target.has_table(data, "second").await);
    let state = target.state().await;
    let applied: Vec<bool> = state
        .migrations()
        .values()
        .map(|state| state.applied().is_some())
        .collect();
    assert_eq!(applied, [true, false]);
    assert!(!target.has_lock().await);
}
