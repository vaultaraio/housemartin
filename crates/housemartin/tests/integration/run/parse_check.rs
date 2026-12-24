//! The parse check against a real server: nothing is sent when the server cannot parse a statement,
//! a resolve gets past one in a stored down, and a long `INSERT` is checked without its data.

use std::num::NonZeroU64;

use housemartin::{DownCommand, Resolution, RunError, Section, StatementToResolve, UpCommand};

use crate::stored_row::row;
use crate::target::Target;

/// Runs an up that must stop at the parse check, and checks that it left nothing behind.
async fn refused_up(target: &Target, files: &[(&str, String)]) -> RunError {
    let error = housemartin::runner!(target.client.clone(), target.source(files))
        .up(UpCommand::All)
        .await
        .err()
        .unwrap_or_else(|| panic!("every statement parses"));
    assert_eq!(error.kind(), "statement-not-parsed");
    assert!(target.rows().await.is_empty());
    assert!(!target.has_lock().await);
    error
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_syntax_error_anywhere_in_the_plan_sends_nothing() {
    let target = Target::new().await;
    let data = &target.data;
    let create = format!("CREATE TABLE {data}.t (id UInt64) ENGINE = MergeTree ORDER BY id");
    let files = [
        (
            "0001_first.sql",
            format!("{create};\n-- housemartin:irreversible\n"),
        ),
        (
            "0002_second.sql",
            String::from("SELECT 1;\nTHIS IS NOT SQL;\n-- housemartin:irreversible\n"),
        ),
    ];

    let error = refused_up(&target, &files).await;

    let RunError::StatementNotParsed {
        version: 2,
        name,
        section: Section::Up,
        position: 2,
        answer,
        answer_without_data: None,
    } = &error
    else {
        panic!("expected statement 2 of the up of migration 2, got {error:?}");
    };
    assert_eq!(name, "second");
    assert_eq!(answer.error_code, 62);
    let message = error.to_string();
    assert!(
        message.contains("nothing was sent")
            && message.contains("correct the statement")
            && message.ends_with(&answer.message),
        "{message}"
    );
    assert!(
        !message.contains("stored down") && !message.contains("resolve"),
        "{message}"
    );
    assert!(!target.has_table(data, "t").await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_down_that_the_server_cannot_parse_is_never_stored() {
    let target = Target::new().await;
    let files = [(
        "0001_first.sql",
        String::from("SELECT 1;\n-- housemartin:down\nTHIS IS NOT SQL;\n"),
    )];

    let error = refused_up(&target, &files).await;

    assert!(
        matches!(
            error,
            RunError::StatementNotParsed {
                version: 1,
                section: Section::Down,
                position: 1,
                ..
            }
        ),
        "{error:?}"
    );
    let message = error.to_string();
    assert!(
        message.contains("correct the statement in its file and run the command again")
            && message
                .contains("resolve as ran, which takes version 1, section down and position 1;"),
        "{message}"
    );
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_stored_down_statement_that_the_server_cannot_parse_can_be_resolved_as_ran() {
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
    let runner = housemartin::runner!(target.client.clone(), target.source(&[]));

    let error = runner
        .down(DownCommand::Count(NonZeroU64::MIN))
        .await
        .expect_err("the server cannot parse the stored down");

    assert_eq!(error.kind(), "statement-not-parsed");
    let message = error.to_string();
    let way_out = "resolve as ran, which takes version 1, section down and position 2;";
    assert!(
        message.contains(way_out),
        "{message:?} does not say {way_out:?}"
    );
    let RunError::StatementNotParsed {
        version,
        section,
        position,
        ..
    } = error
    else {
        panic!("expected a statement that was not parsed, got {error:?}");
    };
    assert_eq!(target.rows().await.len(), 1);
    assert!(!target.has_lock().await);

    runner
        .resolve(
            StatementToResolve {
                version,
                section,
                position,
            },
            Resolution::Ran,
        )
        .await
        .expect("the statement can be resolved");
    runner
        .down(DownCommand::Count(NonZeroU64::MIN))
        .await
        .expect("the down succeeds");

    assert_eq!(
        target.rows_after(1).await,
        [
            row(2, "resolved", 2, ""),
            row(3, "started", 1, "SELECT 1"),
            row(4, "finished", 1, ""),
            row(5, "reverted", 0, ""),
        ]
    );
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_long_insert_passes_the_parse_check_without_its_data() {
    let target = Target::new().await;
    let data = &target.data;
    let limit: u64 = target
        .value("SELECT toUInt64(value) FROM system.settings WHERE name = 'max_query_size'")
        .await;
    let mut insert = format!("INSERT INTO {data}.t (id) VALUES (0)");
    let mut rows = 1_u64;
    while insert.len() as u64 <= limit {
        insert.push_str(&format!(", ({rows})"));
        rows += 1;
    }
    let create = format!("CREATE TABLE {data}.t (id UInt64) ENGINE = MergeTree ORDER BY id");
    let source = target.source(&[(
        "0001_long.sql",
        format!("{create};\n{insert};\n-- housemartin:irreversible\n"),
    )]);

    housemartin::runner!(target.client.clone(), source)
        .up(UpCommand::All)
        .await
        .expect("the up succeeds");

    let stored: u64 = target.value(&format!("SELECT count() FROM {data}.t")).await;
    assert_eq!(stored, rows);
    assert_eq!(target.rows().await[2].text, insert);
    assert!(!target.has_lock().await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn an_insert_refused_with_and_without_its_data_shows_both_answers() {
    let target = Target::new().await;
    let insert = format!("INSERT INTO {}.t id) VALUES (1)", target.data);
    let files = [(
        "0001_first.sql",
        format!("{insert};\n-- housemartin:irreversible\n"),
    )];

    let error = refused_up(&target, &files).await;

    let RunError::StatementNotParsed {
        answer,
        answer_without_data: Some(second),
        ..
    } = &error
    else {
        panic!("expected two answers, got {error:?}");
    };
    assert_eq!((answer.error_code, second.error_code), (62, 62));
    let message = error.to_string();
    assert!(
        message.contains(&answer.message) && message.ends_with(&second.message),
        "{message}"
    );
}
