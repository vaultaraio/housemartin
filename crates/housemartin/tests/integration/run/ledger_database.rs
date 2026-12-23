//! A runner that was given the name of its ledger's database: what its commands do against a real
//! server, and which names it refuses before any request. In a test against a server the settings
//! of the source name another database, which no run may create.

use std::num::NonZeroU64;

use clickhouse::Client;
use housemartin::{
    DownCommand, Resolution, RunError, Runner, Section, Source, StatementToResolve, UpCommand,
};

use super::failure::{into_a_missing_table, one_table};
use crate::target::{LOCK_BY_HAND, Target, holder_by_hand, row};

async fn has_database(target: &Target, database: &str) -> bool {
    let sql = format!("SELECT count() FROM system.databases WHERE name = '{database}'");
    target.value::<u64>(&sql).await == 1
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn an_up_keeps_its_ledger_in_the_database_that_the_runner_was_given() {
    let target = Target::new().await;
    // Only the settings of the source hold the name of this target's ledger database.
    let named = Target::new().await;
    let (create, files) = one_table(&target);

    housemartin::runner!(target.client.clone(), named.source(&files))
        .with_ledger_database(&target.ledger)
        .expect("the name obeys the rule")
        .up(UpCommand::All)
        .await
        .expect("the up succeeds");

    assert_eq!(
        target.rows_after(0).await,
        [
            row(1, "started", 1, &create),
            row(2, "finished", 1, ""),
            row(3, "applied", 0, ""),
        ]
    );
    assert!(!target.has_lock().await);
    assert!(target.has_table(&target.data, "t").await);
    assert!(!has_database(&target, &named.ledger).await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn two_runners_of_one_source_run_at_the_same_time_with_a_ledger_database_each() {
    let first = Target::new().await;
    let second = Target::new().await;
    let named = Target::new().await;
    // The migration names no database, so each client makes the table in its own. The wait keeps
    // each lock held long enough for the two runs to overlap.
    let source = named.source(&[(
        "0001_first.sql",
        String::from(
            "CREATE TABLE trades (id UInt64) ENGINE = MergeTree ORDER BY id;\n\
             SELECT sleep(1);\n\
             -- housemartin:irreversible\n",
        ),
    )]);
    let runner = |target: &Target, label: &str| {
        housemartin::runner!(
            target.client.clone().with_database(&target.data),
            source.clone()
        )
        .with_label(label)
        .with_ledger_database(&target.ledger)
        .expect("the name obeys the rule")
    };
    let first_runner = runner(&first, "first");
    let second_runner = runner(&second, "second");

    let (first_up, second_up) = tokio::join!(
        first_runner.up(UpCommand::All),
        second_runner.up(UpCommand::All)
    );

    first_up.expect("the first up succeeds");
    second_up.expect("the second up succeeds");
    for (target, label) in [(&first, "first"), (&second, "second")] {
        let rows: Vec<(String, String)> = target
            .rows()
            .await
            .into_iter()
            .map(|row| (row.kind, row.label))
            .collect();
        let expected = ["started", "finished", "started", "finished", "applied"]
            .map(|kind| (kind.to_string(), label.to_string()));
        assert_eq!(rows, expected);
        assert!(target.has_table(&target.data, "trades").await);
        assert!(!target.has_lock().await);
    }
    assert!(!has_database(&first, &named.ledger).await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn every_other_command_uses_the_ledger_database_that_the_runner_was_given() {
    let target = Target::new().await;
    let named = Target::new().await;
    let data = &target.data;
    let create = format!("CREATE TABLE {data}.t (id UInt64) ENGINE = MergeTree ORDER BY id");
    let fails = into_a_missing_table(&target);
    let drop = format!("DROP TABLE {data}.t");
    let files = [(
        "0001_first.sql",
        format!("{create};\n{fails};\n-- housemartin:down\n{drop};\n"),
    )];
    let runner = housemartin::runner!(target.client.clone(), named.source(&files))
        .with_ledger_database(&target.ledger)
        .expect("the name obeys the rule");

    let error = runner
        .up(UpCommand::All)
        .await
        .expect_err("the second statement fails");
    let RunError::StatementFailed { query_id, .. } = &error else {
        panic!("expected a failed statement, got {error:?}");
    };
    assert_eq!(*query_id, format!("{}-3", target.ledger));

    // A person creates the missing table, so that the statement can succeed.
    target
        .execute(&format!(
            "CREATE TABLE {data}.missing (x UInt64) ENGINE = MergeTree ORDER BY x"
        ))
        .await;
    let statement = StatementToResolve {
        version: 1,
        section: Section::Up,
        position: 2,
    };
    runner
        .resolve(statement, Resolution::NotRun)
        .await
        .expect("the statement can be resolved");
    runner
        .up(UpCommand::All)
        .await
        .expect("the up succeeds after the resolve");
    runner
        .down(DownCommand::Count(NonZeroU64::MIN))
        .await
        .expect("the down succeeds");
    assert!(!target.has_table(data, "t").await);

    target.lock_by_hand(LOCK_BY_HAND).await;
    let locked = runner
        .up(UpCommand::All)
        .await
        .expect_err("the lock is held");
    assert_eq!(
        locked,
        RunError::Locked {
            database: target.ledger.clone(),
            holder: Box::new(holder_by_hand()),
        }
    );
    runner
        .unlock(&holder_by_hand())
        .await
        .expect("the lock is cleared");
    assert!(!target.has_lock().await);

    let kinds: Vec<String> = target
        .rows()
        .await
        .into_iter()
        .map(|row| row.kind)
        .collect();
    assert_eq!(
        kinds,
        [
            "started", "finished", "started", "unknown", "resolved", "started", "finished",
            "applied", "started", "finished", "reverted", "unlocked",
        ]
    );
    assert!(!has_database(&target, &named.ledger).await);
}

/// The check of a name sends no request, so this test needs no server and runs with the tests
/// that need none.
#[test]
fn a_ledger_database_is_checked_against_the_rule_of_the_setting_when_it_is_given() {
    let source = Source::read(Default::default()).expect("an empty source is valid");
    let given = |name: &str| {
        Runner::new(Client::default(), source.clone(), "a test").with_ledger_database(name)
    };

    for name in [
        "",
        "1ledger",
        "my-ledger",
        "my.ledger",
        "my`ledger",
        "my ledger",
        "ledgér",
    ] {
        let error = given(name).expect_err(name);

        assert_eq!(error.kind(), "bad-ledger-database");
        let message = error.to_string();
        assert!(message.contains(&format!("\"{name}\"")), "{message}");
        assert!(!message.contains("housemartin.toml"), "{message}");
        assert_eq!(
            error,
            RunError::BadLedgerDatabase {
                value: name.to_string()
            }
        );
    }
    for name in ["_ledger", "A1_b"] {
        assert!(given(name).is_ok(), "{name} obeys the rule");
    }
}
