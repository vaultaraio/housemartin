//! A dry run against a real server: what it returns for an `up` and for a `down`, that it changes
//! nothing, and when it is an error.

use std::num::NonZeroU64;

use housemartin::{
    ClosingRow, DownCommand, Plan, PlanError, RunError, Runner, Section, Source, UpCommand,
};

use crate::run::failure::{failed_up, into_a_missing_table, one_table};
use crate::server::client_of_no_server;
use crate::target::{DatabaseUser, LOCK_BY_HAND, Target};

/// A migration of one statement that no down undoes, for a test that runs none of it or only needs
/// it applied.
fn select_one() -> String {
    String::from("SELECT 1;\n-- housemartin:irreversible\n")
}

/// A migration that creates the table of this name in the data database, and drops it in its down.
fn table_with_a_down(target: &Target, table: &str) -> String {
    let data = &target.data;
    format!(
        "CREATE TABLE {data}.{table} (id UInt64) ENGINE = MergeTree ORDER BY id;\n\
         -- housemartin:down\nDROP TABLE {data}.{table};\n"
    )
}

/// The versions of the migrations of the plan, in its order.
fn versions(plan: &Plan) -> Vec<u64> {
    plan.migrations()
        .iter()
        .map(|migration| migration.version().get())
        .collect()
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_dry_run_of_an_up_on_a_target_with_no_ledger_creates_nothing_and_returns_the_plan_of_the_up_that_follows()
 {
    let target = Target::new().await;
    let source = target.source(&[
        ("0001_first.sql", table_with_a_down(&target, "first")),
        ("0002_second.sql", table_with_a_down(&target, "second")),
    ]);
    let runner = housemartin::runner!(target.client.clone(), source);

    let dry = runner
        .dry_run_up(UpCommand::To(1))
        .await
        .expect("the dry run succeeds");

    assert!(!target.has_database(&target.ledger).await);
    assert!(!target.has_table(&target.data, "first").await);
    assert!(!target.has_table(&target.data, "second").await);
    assert_eq!(versions(&dry), [1]);

    let plan = runner.up(UpCommand::To(1)).await.expect("the up succeeds");

    assert_eq!(dry, plan);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_dry_run_is_not_refused_while_a_lock_is_held_and_leaves_the_rows_and_the_lock_as_they_were()
 {
    let target = Target::new().await;
    target.up(&[("0001_first.sql", select_one())]).await;
    target.lock_by_hand(LOCK_BY_HAND).await;
    let rows = target.rows().await;
    let (create, _) = one_table(&target);
    let source = target.source(&[
        ("0001_first.sql", select_one()),
        (
            "0002_second.sql",
            format!("{create};\n-- housemartin:irreversible\n"),
        ),
        ("0003_third.sql", select_one()),
    ]);

    let plan = housemartin::runner!(target.client.clone(), source)
        .dry_run_up(UpCommand::All)
        .await
        .expect("a held lock does not refuse a dry run");

    assert_eq!(versions(&plan), [2, 3]);
    assert_eq!(target.rows().await, rows);
    assert_eq!(target.lock_comment().await, LOCK_BY_HAND);
    assert!(!target.has_table(&target.data, "t").await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_dry_run_ends_with_the_statement_that_the_server_cannot_parse_as_the_up_does() {
    let target = Target::new().await;
    let (create, _) = one_table(&target);
    let source = target.source(&[
        (
            "0001_first.sql",
            format!("{create};\n-- housemartin:irreversible\n"),
        ),
        (
            "0002_second.sql",
            String::from("SELECT 1;\nTHIS IS NOT SQL;\n-- housemartin:irreversible\n"),
        ),
    ]);
    let runner = housemartin::runner!(target.client.clone(), source);

    let dry = runner
        .dry_run_up(UpCommand::All)
        .await
        .expect_err("a statement does not parse");

    assert_eq!(dry.kind(), "statement-not-parsed");
    assert!(
        matches!(
            dry,
            RunError::StatementNotParsed {
                version: 2,
                section: Section::Up,
                position: 2,
                ..
            }
        ),
        "{dry:?}"
    );
    assert!(!target.has_database(&target.ledger).await);
    assert!(!target.has_table(&target.data, "t").await);

    let up = runner
        .up(UpCommand::All)
        .await
        .expect_err("a statement does not parse");

    assert_eq!(dry, up);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_dry_run_ends_with_the_error_of_the_plan_when_a_statement_waits_for_a_person() {
    let target = Target::new().await;
    let (create, _) = one_table(&target);
    let fails = into_a_missing_table(&target);
    let files = [(
        "0001_first.sql",
        format!("{create};\n{fails};\n-- housemartin:irreversible\n"),
    )];
    failed_up(&target, &files).await;
    let rows = target.rows().await;

    let error = housemartin::runner!(target.client.clone(), target.source(&files))
        .dry_run_up(UpCommand::All)
        .await
        .expect_err("a statement waits for a person");

    assert_eq!(error.kind(), "statement-waiting-for-a-person");
    assert_eq!(
        error,
        RunError::Plan(PlanError::StatementWaitingForAPerson {
            version: 1,
            section: Section::Up,
            position: 2,
        })
    );
    assert_eq!(target.rows().await, rows);
    assert!(!target.has_lock().await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_dry_run_of_a_down_returns_the_plan_of_the_stored_downs_and_reverts_nothing() {
    let target = Target::new().await;
    target
        .up(&[
            ("0001_first.sql", table_with_a_down(&target, "first")),
            ("0002_second.sql", table_with_a_down(&target, "second")),
        ])
        .await;
    // The source holds no migration, so the plan can only come from the stored down.
    let runner = housemartin::runner!(target.client.clone(), target.source(&[]));
    let rows = target.rows().await;

    let dry = runner
        .dry_run_down(DownCommand::Count(NonZeroU64::MIN))
        .await
        .expect("the dry run succeeds");

    assert_eq!(versions(&dry), [2]);
    let migration = &dry.migrations()[0];
    assert_eq!(migration.name(), "second");
    let statements: Vec<(u32, &str)> = migration
        .statements()
        .iter()
        .map(|statement| (statement.position(), statement.text()))
        .collect();
    let drop = format!("DROP TABLE {}.second", target.data);
    assert_eq!(statements, [(1, drop.as_str())]);
    assert_eq!(migration.closing_row(), &ClosingRow::Reverted);
    assert!(target.has_table(&target.data, "first").await);
    assert!(target.has_table(&target.data, "second").await);
    assert_eq!(target.rows().await, rows);

    let plan = runner
        .down(DownCommand::Count(NonZeroU64::MIN))
        .await
        .expect("the down succeeds");

    assert_eq!(dry, plan);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_dry_run_of_a_down_ends_with_the_stored_statement_that_the_server_cannot_parse_as_the_down_does()
 {
    let target = Target::new().await;
    target.up(&[]).await;
    // An up never stores a down that the server cannot parse, so the test writes the row itself.
    target
        .execute(&format!(
            "INSERT INTO {}.ledger (seq, kind, format, version, name, checksum, down, build, label) \
             VALUES (1, 'applied', 1, 1, 'first', '{}', ['SELECT 1', 'THIS IS NOT SQL'], \
             'written by hand', '')",
            target.ledger,
            "0".repeat(64)
        ))
        .await;
    let rows = target.rows().await;
    let runner = housemartin::runner!(target.client.clone(), target.source(&[]));

    let dry = runner
        .dry_run_down(DownCommand::Count(NonZeroU64::MIN))
        .await
        .expect_err("the server cannot parse the stored down");

    assert_eq!(dry.kind(), "statement-not-parsed");
    assert!(
        matches!(
            dry,
            RunError::StatementNotParsed {
                version: 1,
                section: Section::Down,
                position: 2,
                ..
            }
        ),
        "{dry:?}"
    );
    assert_eq!(target.rows().await, rows);
    assert!(!target.has_lock().await);

    let down = runner
        .down(DownCommand::Count(NonZeroU64::MIN))
        .await
        .expect_err("the server cannot parse the stored down");

    let RunError::DownInterrupted {
        version_to_keep: 0,
        reverted,
        planned: 1,
        error,
    } = down
    else {
        panic!("expected an interrupted down, got {down}");
    };
    assert!(reverted.is_empty());
    assert_eq!(dry, *error);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_dry_run_reads_the_ledger_database_that_the_runner_was_given() {
    let target = Target::new().await;
    // Only the settings of the source hold the name of this target's ledger database.
    let named = Target::new().await;
    target.up(&[("0001_first.sql", select_one())]).await;
    let source = named.source(&[
        ("0001_first.sql", select_one()),
        ("0002_second.sql", select_one()),
    ]);

    let plan = housemartin::runner!(target.client.clone(), source)
        .with_ledger_database(&target.ledger)
        .expect("the name obeys the rule")
        .dry_run_up(UpCommand::All)
        .await
        .expect("the dry run succeeds");

    assert_eq!(versions(&plan), [2]);
    assert!(!target.has_database(&named.ledger).await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_dry_run_is_an_error_for_a_user_who_may_not_read_the_ledger_and_needs_no_other_right() {
    let target = Target::new().await;
    target.up(&[("0001_first.sql", select_one())]).await;
    let user = DatabaseUser::new(&target).await;
    let (create, _) = one_table(&target);
    let source = target.source(&[
        ("0001_first.sql", select_one()),
        (
            "0002_second.sql",
            format!("{create};\n-- housemartin:irreversible\n"),
        ),
    ]);
    let runner = housemartin::runner!(target.client.clone().with_user(&user.name), source);

    let error = runner
        .dry_run_up(UpCommand::All)
        .await
        .expect_err("the user has no grant");

    assert_eq!(error.kind(), "request-failed");
    let RunError::RequestFailed {
        purpose,
        error: request,
    } = &error
    else {
        panic!("expected a failed request, got {error:?}");
    };
    assert_eq!((*purpose, request.error_code), ("read the ledger", 497));
    let up = runner
        .up(UpCommand::All)
        .await
        .expect_err("the ledger is hidden");
    let RunError::RequestFailed { purpose, error } = up else {
        panic!("expected a failed request, got {up:?}");
    };
    assert_eq!((purpose, error.error_code), ("read the ledger", 497));
    assert!(!target.has_lock().await);

    target
        .execute(&format!(
            "GRANT SELECT ON {}.ledger TO {}",
            target.ledger, user.name
        ))
        .await;

    let plan = runner
        .dry_run_up(UpCommand::All)
        .await
        .expect("the user may read the ledger");

    assert_eq!(versions(&plan), [2]);
    let texts: Vec<&str> = plan.migrations()[0]
        .statements()
        .iter()
        .map(|statement| statement.text())
        .collect();
    assert_eq!(texts, [create.as_str()]);
}

/// This test needs no server, so it runs with the tests that need none.
#[tokio::test]
async fn a_dry_run_of_a_server_that_does_not_answer_ends_at_its_first_step() {
    let source = Source::read(Default::default()).expect("an empty source is valid");
    let runner = Runner::new(client_of_no_server(), source, "a test");

    let up = runner
        .dry_run_up(UpCommand::All)
        .await
        .expect_err("no server answers");
    let down = runner
        .dry_run_down(DownCommand::To(0))
        .await
        .expect_err("no server answers");

    assert_eq!(up.kind(), "server-not-answering");
    assert_eq!(down.kind(), "server-not-answering");
}
