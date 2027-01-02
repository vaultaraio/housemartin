//! A `status` against a real server: what it shows of a target, that it changes nothing, and when
//! it is an error.

use housemartin::ListedState::{self, Applied, PartlyApplied, Pending};
use housemartin::{
    LedgerError, LedgerState, MigrationState, PlanError, RunError, Runner, Section, Source,
    StatementState, Status,
};

use crate::run::failure::{failed_up, into_a_missing_table, one_table};
use crate::server::client_of_no_server;
use crate::target::{DatabaseUser, LOCK_BY_HAND, Target, holder_by_hand};

/// Two irreversible migrations.
fn two_files() -> [(&'static str, String); 2] {
    ["0001_first.sql", "0002_second.sql"].map(|file| {
        (
            file,
            String::from("SELECT 1;\n-- housemartin:irreversible\n"),
        )
    })
}

/// The status of the target, read with these migration files as the source. It must succeed.
async fn status_of(target: &Target, files: &[(&str, String)]) -> Status {
    housemartin::runner!(target.client.clone(), target.source(files))
        .status()
        .await
        .unwrap_or_else(|error| panic!("the status fails: {error}"))
}

/// The versions of the migrations that the plan would apply, in its order.
fn pending(status: &Status) -> Vec<u64> {
    status
        .up_plan()
        .unwrap_or_else(|error| panic!("the plan is refused: {error}"))
        .migrations()
        .iter()
        .map(|migration| migration.version().get())
        .collect()
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_status_of_a_target_with_no_ledger_database_shows_every_migration_as_pending_and_creates_nothing()
 {
    let target = Target::new().await;

    let status = status_of(&target, &two_files()).await;

    assert_eq!(status.ledger_database(), target.ledger);
    assert_eq!(status.lock_holder(), None);
    assert_eq!(status.ledger(), &LedgerState::default());
    assert_eq!(pending(&status), [1, 2]);
    assert!(!target.has_database(&target.ledger).await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_status_of_a_ledger_database_with_no_table_reads_an_empty_ledger_and_creates_no_table() {
    let target = Target::new().await;
    let ledger = &target.ledger;
    target.execute(&format!("CREATE DATABASE {ledger}")).await;

    let status = status_of(&target, &two_files()).await;

    assert_eq!(status.lock_holder(), None);
    assert_eq!(status.ledger(), &LedgerState::default());
    assert_eq!(pending(&status), [1, 2]);
    let tables = format!("SELECT count() FROM system.tables WHERE database = '{ledger}'");
    assert_eq!(target.value::<u64>(&tables).await, 0);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_status_changes_nothing_and_is_not_refused_while_a_lock_is_held() {
    let target = Target::new().await;
    let sql = String::from("SELECT 1;\n-- housemartin:irreversible\n");
    target.up(&[("0001_first.sql", sql.clone())]).await;
    target.lock_by_hand(LOCK_BY_HAND).await;
    let rows = target.rows().await;
    // The first file has another name by now. Its text, and so its checksum, is the same.
    let files = [
        ("0001_renamed.sql", sql.clone()),
        ("0002_second.sql", sql.clone()),
        ("0003_third.sql", sql),
    ];

    let status = status_of(&target, &files).await;

    assert_eq!(status.lock_holder(), Some(&holder_by_hand()));
    assert_eq!(status.ledger(), &target.state().await);
    let names: Vec<&str> = status
        .ledger()
        .migrations()
        .values()
        .map(MigrationState::name)
        .collect();
    assert_eq!(names, ["first"]);
    assert_eq!(pending(&status), [2, 3]);
    assert_eq!(target.rows().await, rows);
    assert_eq!(target.lock_comment().await, LOCK_BY_HAND);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_status_reads_the_ledger_database_that_the_runner_was_given() {
    let target = Target::new().await;
    // Only the settings of the source hold the name of this target's ledger database.
    let named = Target::new().await;
    target.up(&two_files()).await;

    let status = housemartin::runner!(target.client.clone(), named.source(&two_files()))
        .with_ledger_database(&target.ledger)
        .expect("the name obeys the rule")
        .status()
        .await
        .expect("the status succeeds");

    assert_eq!(status.ledger_database(), target.ledger);
    assert_eq!(status.ledger(), &target.state().await);
    assert!(pending(&status).is_empty());
    assert!(!target.has_database(&named.ledger).await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_status_after_a_failed_statement_shows_where_the_migration_stopped_and_why_an_up_is_refused()
 {
    let target = Target::new().await;
    let (create, _) = one_table(&target);
    let fails = into_a_missing_table(&target);
    let files = [(
        "0001_first.sql",
        format!("{create};\n{fails};\n-- housemartin:irreversible\n"),
    )];
    failed_up(&target, &files).await;
    let rows = target.rows().await;

    let status = status_of(&target, &files).await;

    assert_eq!(status.ledger(), &target.state().await);
    let migration = status
        .ledger()
        .migrations()
        .values()
        .next()
        .expect("the ledger holds the migration");
    assert!(migration.applied().is_none() && migration.is_partly_applied());
    let statements: Vec<(u32, StatementState)> = migration
        .attempt()
        .iter()
        .map(|statement| (statement.position(), statement.state()))
        .collect();
    assert_eq!(
        statements,
        [
            (1, StatementState::Done),
            (2, StatementState::WaitingForAPerson),
        ]
    );
    assert_eq!(
        status.up_plan(),
        Err(&PlanError::StatementWaitingForAPerson {
            version: 1,
            section: Section::Up,
            position: 2,
        })
    );
    assert_eq!(status.lock_holder(), None);
    assert!(!target.has_lock().await);
    assert_eq!(target.rows().await, rows);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_status_shows_the_refusal_of_an_up_when_the_file_of_an_applied_migration_changed() {
    let target = Target::new().await;
    target.up(&two_files()).await;
    let changed = [(
        "0001_first.sql",
        String::from("SELECT 2;\n-- housemartin:irreversible\n"),
    )];

    let status = status_of(&target, &changed).await;

    assert_eq!(
        status.up_plan(),
        Err(&PlanError::AppliedMigrationChanged {
            version: 1,
            file: "0001_first.sql".into(),
        })
    );
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_status_shows_an_applied_migration_with_no_file_by_its_name_in_the_ledger_and_as_ahead() {
    let target = Target::new().await;
    let files = two_files();
    target.up(&files).await;

    let status = status_of(&target, &files[..1]).await;

    let names: Vec<(u64, &str)> = status
        .ledger()
        .migrations()
        .iter()
        .map(|(version, state)| (version.get(), state.name()))
        .collect();
    assert_eq!(names, [(1, "first"), (2, "second")]);
    let plan = status.up_plan().expect("an up is not refused");
    let ahead: Vec<u64> = plan.ahead().iter().map(|version| version.get()).collect();
    assert_eq!(ahead, [2]);
    assert!(plan.migrations().is_empty());
}

/// Everything that the listing of a status holds about one migration.
type Listed<'a> = (
    u64,
    &'a str,
    Option<&'a str>,
    ListedState,
    &'a [PlanError],
    bool,
);

/// The listing of a status, in its order.
fn listed(status: &Status) -> Vec<Listed<'_>> {
    status
        .listing()
        .migrations()
        .iter()
        .map(|migration| {
            (
                migration.version().get(),
                migration.name(),
                migration.file_name(),
                migration.state(),
                migration.reasons(),
                migration.is_ahead(),
            )
        })
        .collect()
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_status_after_a_statement_failed_in_the_second_of_three_migrations_lists_the_third_as_pending()
 {
    let target = Target::new().await;
    let (create, _) = one_table(&target);
    let fails = into_a_missing_table(&target);
    let irreversible = String::from("SELECT 1;\n-- housemartin:irreversible\n");
    let files = [
        ("0001_first.sql", irreversible.clone()),
        (
            "0002_second.sql",
            format!("{create};\n{fails};\n-- housemartin:irreversible\n"),
        ),
        ("0003_third.sql", irreversible),
    ];
    failed_up(&target, &files).await;

    let status = status_of(&target, &files).await;

    let waiting = [PlanError::StatementWaitingForAPerson {
        version: 2,
        section: Section::Up,
        position: 2,
    }];
    let expected: [Listed<'_>; 3] = [
        (1, "first", Some("0001_first.sql"), Applied, &[], false),
        (
            2,
            "second",
            Some("0002_second.sql"),
            PartlyApplied,
            &waiting,
            false,
        ),
        (3, "third", Some("0003_third.sql"), Pending, &[], false),
    ];
    assert_eq!(listed(&status), expected);
    assert_eq!(status.up_plan(), Err(&waiting[0]));
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_status_lists_an_applied_migration_whose_file_is_gone_while_another_migration_has_a_reason()
 {
    let target = Target::new().await;
    target.up(&two_files()).await;
    let edited = String::from("SELECT 2;\n-- housemartin:irreversible\n");

    let status = status_of(&target, &[("0001_first.sql", edited)]).await;

    let changed = [PlanError::AppliedMigrationChanged {
        version: 1,
        file: "0001_first.sql".into(),
    }];
    let expected: [Listed<'_>; 2] = [
        (1, "first", Some("0001_first.sql"), Applied, &changed, false),
        (2, "second", None, Applied, &[], true),
    ];
    assert_eq!(listed(&status), expected);
    // The plan alone shows no migration 2.
    assert_eq!(status.up_plan(), Err(&changed[0]));
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_status_of_a_ledger_that_the_core_refuses_is_the_error_of_the_ledger() {
    let target = Target::new().await;
    target.up(&two_files()).await;
    target
        .execute(&format!(
            "ALTER TABLE {}.ledger DELETE WHERE seq = 2",
            target.ledger
        ))
        .await;

    let error = housemartin::runner!(target.client.clone(), target.source(&two_files()))
        .status()
        .await
        .expect_err("a row is gone");

    assert_eq!(error.kind(), "sequence-number-gap");
    assert_eq!(
        error,
        RunError::Ledger(LedgerError::SequenceNumberGap { missing: 2 })
    );
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_status_by_a_user_who_may_not_read_the_ledger_or_see_the_lock_is_an_error() {
    let target = Target::new().await;
    let ledger = &target.ledger;
    let files = two_files();
    target.up(&files).await;
    let user = DatabaseUser::new(&target).await;
    let runner = housemartin::runner!(
        target.client.clone().with_user(&user.name),
        target.source(&files)
    );

    // The user has no right on the ledger.
    let error = runner.status().await.expect_err("the user has no grant");

    assert_refused_by_the_server(&error, "read the ledger");

    // The user gets the right to read the ledger, and no lock is held.
    target
        .execute(&format!("GRANT SELECT ON {ledger}.ledger TO {}", user.name))
        .await;

    let status = runner.status().await.expect("the user may read the ledger");

    assert_eq!(status.ledger(), &target.state().await);
    assert_eq!(status.lock_holder(), None);

    // A lock is held now, and the user may not see it.
    target.lock_by_hand(LOCK_BY_HAND).await;

    let error = runner.status().await.expect_err("a lock is held");

    assert_refused_by_the_server(&error, "read the table of the lock");
    assert_eq!(target.lock_comment().await, LOCK_BY_HAND);
}

/// Checks that the status ended at this request because the server's answer was that the database
/// user lacks a right.
fn assert_refused_by_the_server(error: &RunError, expected_purpose: &str) {
    assert_eq!(error.kind(), "request-failed");
    let RunError::RequestFailed {
        purpose,
        error: request,
    } = error
    else {
        panic!("expected a failed request, got {error:?}");
    };
    assert_eq!((*purpose, request.error_code), (expected_purpose, 497));
    assert!(error.to_string().ends_with(&request.message), "{error}");
}

/// This test needs no server, so it runs with the tests that need none.
#[tokio::test]
async fn a_status_of_a_server_that_does_not_answer_ends_at_its_first_step() {
    let source = Source::read(Default::default()).expect("an empty source is valid");
    let runner = Runner::new(client_of_no_server(), source, "a test");

    let error = runner.status().await.expect_err("no server answers");

    assert_eq!(error.kind(), "server-not-answering");
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn status_does_not_give_old_rows_a_new_revision() {
    let target = Target::new().await;
    let files = one_table(&target).1;
    target.up(&files).await;
    let database = &target.ledger;
    target
        .execute(&format!(
            "CREATE TABLE {database}.copy CLONE AS {database}.ledger"
        ))
        .await;
    target
        .execute(&format!("TRUNCATE TABLE {database}.copy"))
        .await;
    let old = target.state().await;
    let read = async |client| {
        housemartin::runner!(client, target.source(&files))
            .status()
            .await
    };
    let unidentified = crate::relay::Pause::LoseAnswer(|sql| sql.contains("toString(uuid)"))
        .during(read, async || {})
        .await
        .expect("the missing UUID reply does not prevent checking the ledger");
    assert_eq!(unidentified.ledger(), &old);
    assert_eq!(unidentified.revision(), None);

    let status = crate::relay::Pause::After(|sql| sql.starts_with("SELECT seq, kind"))
        .during(read, async || {
            target
                .execute(&format!(
                    "EXCHANGE TABLES {database}.ledger AND {database}.copy"
                ))
                .await
        })
        .await
        .expect("the original rows are still useful");
    assert_eq!(status.ledger(), &old);
    assert_eq!(status.revision(), None);
    assert!(target.rows().await.is_empty());
}
