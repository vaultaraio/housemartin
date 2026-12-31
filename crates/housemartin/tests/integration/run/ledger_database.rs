//! A ledger has a database of its own and records the current database of its first run.
//! These tests check both names against a real server.

use std::num::NonZeroU64;

use clickhouse::Client;
use housemartin::{
    DownCommand, Resolution, RunError, Runner, Section, Source, StatementToResolve, UpCommand,
};

use super::failure::{create_the_missing_table, into_a_missing_table, one_table};
use crate::stored_row::row;
use crate::target::{DatabaseUser, LOCK_BY_HAND, Target, holder_by_hand, revision_of};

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
    assert!(!target.has_database(&named.ledger).await);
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
    assert!(!first.has_database(&named.ledger).await);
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

    // The next up sends the failed statement again, and this time it must succeed.
    create_the_missing_table(&target).await;
    let statement = StatementToResolve {
        version: 1,
        section: Section::Up,
        position: 2,
    };
    runner
        .resolve(statement, Resolution::NotRun, revision_of(&runner).await)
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
            guarded: false,
            database: target.ledger.clone(),
            holder: Box::new(holder_by_hand()),
        }
    );
    runner
        .unlock(&holder_by_hand())
        .await
        .expect("the lock is cleared");
    assert!(!target.has_lock().await);

    assert_eq!(
        target.kinds().await,
        [
            "started", "finished", "started", "unknown", "resolved", "started", "finished",
            "applied", "started", "finished", "reverted", "unlocked",
        ]
    );
    assert!(!target.has_database(&named.ledger).await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_different_database_refuses_every_command_before_the_lock() {
    let target = Target::new().await;
    let other = Target::new().await;
    let source = target.source(&[(
        "0001_first.sql",
        "SELECT 1;\n-- housemartin:down\nSELECT 2;\n".into(),
    )]);
    let original = target.client.clone().with_database(&target.data);
    let initial = housemartin::runner!(original, source.clone());
    initial
        .up(UpCommand::All)
        .await
        .expect("the first up creates the ledger");
    let rows = target.rows().await;
    let database = &target.ledger;
    let comment: String = target
        .value(&format!(
            "SELECT comment FROM system.tables WHERE database = '{database}' AND name = 'ledger' \
             LIMIT 1 SETTINGS max_execution_time = 30, max_rows_to_read = 1000000"
        ))
        .await;
    assert_eq!(
        comment,
        format!(r#"{{"housemartin:database:v1":"{}"}}"#, target.data)
    );

    let reviewed = revision_of(&initial).await;
    let switched = target.client.clone().with_database(&other.data);
    let runner = housemartin::runner!(switched.clone(), source);
    let expected = RunError::DatabaseDiffers {
        database: database.clone(),
        current: other.data.clone(),
        expected: target.data.clone(),
    };
    let down = DownCommand::Count(NonZeroU64::MIN);
    let statement = StatementToResolve {
        version: 1,
        section: Section::Down,
        position: 1,
    };
    target.lock_by_hand(LOCK_BY_HAND).await;
    assert_eq!(runner.status().await, Err(expected.clone()));
    assert_eq!(runner.history().await, Err(expected.clone()));
    assert_eq!(
        runner.dry_run_up(UpCommand::All).await,
        Err(expected.clone())
    );
    assert_eq!(runner.dry_run_down(down).await, Err(expected.clone()));
    assert_eq!(
        runner.prepare_down(down).await.expect_err("wrong database"),
        expected
    );
    assert_eq!(runner.up(UpCommand::All).await, Err(expected.clone()));
    assert_eq!(runner.down(down).await, Err(expected.clone()));
    assert_eq!(
        runner.resolve(statement, Resolution::Ran, reviewed).await,
        Err(expected.clone())
    );
    assert_eq!(runner.unlock(&holder_by_hand()).await, Err(expected));
    assert_eq!(target.lock_comment().await, LOCK_BY_HAND);

    let insert = switched
        .query("INSERT INTO ?.ledger (seq) SETTINGS async_insert = 0 VALUES (4)")
        .bind(clickhouse::sql::Identifier(database))
        .execute()
        .await
        .expect_err("a writer that ignores the comment cannot insert");
    assert_eq!(housemartin::RequestError::from(insert).error_code, 469);
    assert_eq!(target.rows().await, rows);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn an_unbound_ledger_needs_a_verified_database() {
    let target = Target::new().await;
    let (ledger, data) = (&target.ledger, &target.data);
    let source = target.source(&[(
        "0001_first.sql",
        "CREATE TABLE trades (id UInt64) ENGINE = MergeTree ORDER BY id;\n\
         -- housemartin:down\nDROP TABLE trades;\n"
            .into(),
    )]);
    let client = target.client.clone().with_database(data);
    let runner = housemartin::runner!(client.clone(), source.clone());
    runner
        .up(UpCommand::All)
        .await
        .expect("the table is created");
    let rows = target.rows().await;
    let expected = RunError::LedgerNotBound {
        database: ledger.clone(),
        current: data.clone(),
    };
    let hidden = client.with_setting("additional_table_filters", "{'system.tables':'0'}");
    let hidden = housemartin::runner!(hidden, source);
    assert_eq!(hidden.status().await, Err(expected.clone()));
    assert_eq!(hidden.up(UpCommand::All).await, Err(expected.clone()));
    assert!(!target.has_lock().await);

    // Removing only the new metadata leaves the ledger and rows of an older runner.
    target
        .execute(&format!(
            "ALTER TABLE {ledger}.ledger DROP CONSTRAINT housemartin_database"
        ))
        .await;
    for comment in [
        "",
        "private notes",
        r#"{"housemartin:database:v2":"private notes"}"#,
        r#"{"housemartin:database:v1":""}"#,
        r#"{"housemartin:database:v1":"private notes","extra":0}"#,
    ] {
        target
            .client
            .query("ALTER TABLE ?.ledger MODIFY COMMENT ?")
            .bind(clickhouse::sql::Identifier(ledger))
            .bind(comment)
            .execute()
            .await
            .expect("the comment changes");
        let error = runner
            .status()
            .await
            .expect_err("the ledger has no recognized binding");
        assert_eq!(error, expected);
        assert_eq!(error.kind(), "ledger-not-bound");
        assert!(error.to_string().contains("Verify the original database"));
        assert!(!error.to_string().contains("private notes"));
        assert_eq!(runner.up(UpCommand::All).await, Err(expected.clone()));
        assert!(!target.has_lock().await);
        assert_eq!(target.rows().await, rows);
    }

    target
        .execute(&format!("ALTER TABLE {ledger}.ledger MODIFY COMMENT ''"))
        .await;
    assert!(target.has_table(data, "trades").await);
    target
        .execute(&format!(
            r#"ALTER TABLE {ledger}.ledger
               ADD CONSTRAINT housemartin_database CHECK currentDatabase() = '{data}',
               MODIFY COMMENT '{{"housemartin:database:v1":"{data}"}}'"#
        ))
        .await;
    assert_eq!(
        runner.status().await.expect("verified ledger").ledger(),
        &target.state().await
    );
    runner
        .down(DownCommand::To(0))
        .await
        .expect("the stored down can run");
    assert_eq!(target.rows().await[..rows.len()], rows);
    assert!(!target.has_table(data, "trades").await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_run_keeps_the_database_it_started_in() {
    let client = crate::server::client();
    tokio::join!(
        change_default_during_up(client.clone()),
        change_default_during_up(client.with_setting("database", "")),
    );
}

async fn change_default_during_up(client: Client) {
    let target = Target::new().await;
    let other = Target::new().await;
    let (ledger, original, switched) = (&target.ledger, &target.data, &other.data);
    target.execute(&format!("CREATE DATABASE {ledger}")).await;
    let user = DatabaseUser::of_a_run(&target).await;
    user.may_drop_the_lock(&target).await;
    for database in [original, switched] {
        target
            .execute(&format!(
                "GRANT CREATE TABLE ON {database}.* TO {}",
                user.name
            ))
            .await;
    }
    let set_default = |name: &str| format!("ALTER USER {} DEFAULT DATABASE {name}", user.name);
    target.execute(&set_default(original)).await;
    let source = target.source(&[(
        "0001_first.sql",
        format!(
            "SELECT sleep(2);\n\
             CREATE TABLE trades (id UInt64) ENGINE = MergeTree ORDER BY id;\n\
             CREATE TABLE {switched}.quotes (id UInt64) ENGINE = MergeTree ORDER BY id;\n\
             -- housemartin:irreversible\n"
        ),
    )]);
    let runner = housemartin::runner!(client.with_user(&user.name), source);
    let running = runner.clone();
    let up = tokio::spawn(async move { running.up(UpCommand::All).await });
    target
        .wait_for(
            &up,
            &format!(
                "SELECT count() FROM system.processes WHERE query_id = '{ledger}-1' \
                 LIMIT 1 SETTINGS max_execution_time = 30, max_rows_to_read = 1000000"
            ),
        )
        .await;
    target.execute(&set_default(switched)).await;

    let result = up.await;
    assert!(matches!(result, Ok(Ok(_))), "the run failed: {result:?}");
    assert!(target.has_table(original, "trades").await);
    assert!(!other.has_table(switched, "trades").await);
    assert!(other.has_table(switched, "quotes").await);
    assert!(!target.has_lock().await);
    assert_eq!(
        runner.status().await,
        Err(RunError::DatabaseDiffers {
            database: ledger.clone(),
            current: switched.clone(),
            expected: original.clone(),
        })
    );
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
