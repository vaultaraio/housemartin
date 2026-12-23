//! A run that fails: against a real server, what the ledger records, what the caller is told and
//! what the next run does, and with no server, that the run ends at its first step.

use std::net::TcpStream;

use housemartin::clickhouse::Client;
use housemartin::{LockHolder, PlanError, RunError, Runner, Section, UpCommand};

use crate::server::free_port;
use crate::target::{StoredRow, Target, macro_build};

/// A statement that passes the parse check and fails when it runs, with code 60: it names a table
/// that does not exist.
pub(super) fn into_a_missing_table(target: &Target) -> String {
    format!("INSERT INTO {}.missing SELECT 1", target.data)
}

/// The table that a failed statement names, as a person would create it.
pub(super) async fn create_the_missing_table(target: &Target) {
    target
        .execute(&format!(
            "CREATE TABLE {}.missing (x UInt64) ENGINE = MergeTree ORDER BY x",
            target.data
        ))
        .await;
}

/// A migration with one statement that succeeds, and the statement.
pub(super) fn one_table(target: &Target) -> (String, [(&'static str, String); 1]) {
    let create = format!(
        "CREATE TABLE {}.t (id UInt64) ENGINE = MergeTree ORDER BY id",
        target.data
    );
    let file = format!("{create};\n-- housemartin:irreversible\n");
    (create, [("0001_first.sql", file)])
}

/// Makes the ledger with an `up` that has nothing to do, then makes the server refuse every row
/// of one kind.
pub(super) async fn refuse_rows_of_kind(target: &Target, kind: &str) {
    housemartin::runner!(target.client.clone(), target.source(&[]))
        .up(UpCommand::All)
        .await
        .unwrap_or_else(|error| panic!("an up with nothing to do fails: {error}"));
    target
        .execute(&format!(
            "ALTER TABLE {}.ledger ADD CONSTRAINT refused CHECK kind != '{kind}'",
            target.ledger
        ))
        .await;
}

pub(super) async fn failed_up(target: &Target, files: &[(&str, String)]) -> RunError {
    let error = housemartin::runner!(target.client.clone(), target.source(files))
        .up(UpCommand::All)
        .await
        .err()
        .unwrap_or_else(|| panic!("the run does not fail"));
    assert!(!target.has_lock().await);
    error
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_failed_statement_is_recorded_as_unknown_and_stops_the_next_up() {
    let target = Target::new().await;
    let (create, _) = one_table(&target);
    let fails = into_a_missing_table(&target);
    let files = [(
        "0001_first.sql",
        format!("{create};\n{fails};\n-- housemartin:irreversible\n"),
    )];

    let error = failed_up(&target, &files).await;

    assert_eq!(error.kind(), "statement-failed");
    let RunError::StatementFailed {
        version: 1,
        name,
        section: Section::Up,
        position: 2,
        query_id,
        answer,
    } = &error
    else {
        panic!("expected statement 2 of the up of migration 1, got {error:?}");
    };
    assert_eq!(name, "first");
    assert_eq!(*query_id, format!("{}-3", target.ledger));
    assert_eq!(answer.error_code, 60);
    let message = error.to_string();
    assert!(
        message.contains("unknown")
            && message.contains("resolve")
            && message.contains(query_id.as_str())
            && message.ends_with(&answer.message),
        "{message}"
    );
    let run = target.written_by(macro_build(), "").await;
    let row = |seq, kind, position, text: &str| {
        run.row(seq, kind, 1, "first")
            .statement("up", position, text)
    };
    let expected = [
        row(1, "started", 1, &create),
        row(2, "finished", 1, ""),
        row(3, "started", 2, &fails),
        StoredRow {
            error_code: 60,
            message: answer.message.clone(),
            ..row(4, "unknown", 2, "")
        },
    ];
    assert_eq!(target.rows_without_times().await, expected);

    let next = failed_up(&target, &files).await;

    assert_eq!(next.kind(), "statement-waiting-for-a-person");
    assert_eq!(
        next,
        RunError::Plan(PlanError::StatementWaitingForAPerson {
            version: 1,
            section: Section::Up,
            position: 2,
        })
    );
    assert_eq!(target.rows().await.len(), 4);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_mutation_that_fails_makes_the_run_fail() {
    let target = Target::new().await;
    let data = &target.data;
    let files = [(
        "0001_first.sql",
        format!(
            "CREATE TABLE {data}.t (x UInt64) ENGINE = MergeTree ORDER BY tuple();\n\
             INSERT INTO {data}.t SELECT 1;\n\
             ALTER TABLE {data}.t UPDATE x = throwIf(x = 1, 'boom') WHERE 1;\n\
             -- housemartin:irreversible\n"
        ),
    )];

    let error = failed_up(&target, &files).await;

    assert_eq!(error.kind(), "statement-failed");
    let RunError::StatementFailed { answer, .. } = &error else {
        panic!("expected a failed statement, got {error:?}");
    };
    assert_eq!(answer.error_code, 341);
    let last = target.rows().await.pop().expect("the ledger has rows");
    assert_eq!((last.kind.as_str(), last.error_code), ("unknown", 341));
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_started_row_that_cannot_be_written_sends_no_statement() {
    let target = Target::new().await;
    let (_, files) = one_table(&target);
    refuse_rows_of_kind(&target, "started").await;

    let error = failed_up(&target, &files).await;

    assert_eq!(error.kind(), "request-failed");
    let RunError::RequestFailed { error: request, .. } = &error else {
        panic!("expected a failed request, got {error:?}");
    };
    assert_eq!(request.error_code, 469);
    assert!(!target.has_table(&target.data, "t").await);
    assert!(target.rows().await.is_empty());
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_finished_statement_whose_row_cannot_be_written_gives_that_answer() {
    let target = Target::new().await;
    let (_, files) = one_table(&target);
    refuse_rows_of_kind(&target, "finished").await;

    let error = failed_up(&target, &files).await;

    assert_eq!(error.kind(), "outcome-not-written");
    let RunError::OutcomeNotWritten {
        answer: None,
        error: request,
        ..
    } = &error
    else {
        panic!("expected a success that was not written, got {error:?}");
    };
    assert_eq!(request.error_code, 469);
    let message = error.to_string();
    assert!(
        message.contains("answered it with no error")
            && message.contains("resolve")
            && message.ends_with(&request.message),
        "{message}"
    );
    assert!(target.has_table(&target.data, "t").await);
    let kinds: Vec<String> = target
        .rows()
        .await
        .into_iter()
        .map(|row| row.kind)
        .collect();
    assert_eq!(kinds, ["started"]);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_failed_statement_whose_row_cannot_be_written_gives_the_servers_answer() {
    let target = Target::new().await;
    let files = [(
        "0001_first.sql",
        format!(
            "{};\n-- housemartin:irreversible\n",
            into_a_missing_table(&target)
        ),
    )];
    refuse_rows_of_kind(&target, "unknown").await;

    let error = failed_up(&target, &files).await;

    assert_eq!(error.kind(), "outcome-not-written");
    let RunError::OutcomeNotWritten {
        answer: Some(answer),
        error: request,
        ..
    } = &error
    else {
        panic!("expected a failure that was not written, got {error:?}");
    };
    assert_eq!((answer.error_code, request.error_code), (60, 469));
    let message = error.to_string();
    assert!(
        message.contains("answered it with an error")
            && message.contains(&answer.message)
            && message.ends_with(&request.message),
        "{message}"
    );
}

/// This test needs no server, so it runs with the tests that need none.
#[tokio::test]
async fn a_server_that_does_not_answer_ends_the_run_at_its_first_step() {
    let source = housemartin::Source::read(Default::default()).expect("an empty source is valid");
    let port = free_port();
    let client = Client::default().with_url(format!("http://127.0.0.1:{port}"));
    let runner = Runner::new(client, source, "a test");
    // What the operating system of this machine says to a connection that nothing answers.
    let refusal = TcpStream::connect(("127.0.0.1", port))
        .expect_err("nothing listens on the port")
        .to_string();

    let error = runner
        .up(UpCommand::All)
        .await
        .expect_err("no server answers");

    assert_eq!(error.kind(), "server-not-answering");
    let RunError::ServerNotAnswering { error: request } = &error else {
        panic!("expected a server that does not answer, got {error:?}");
    };
    assert_eq!(request.error_code, 0);
    assert_eq!(
        request.message,
        format!("network error: client error (Connect): tcp connect error: {refusal}")
    );
    let message = error.to_string();
    assert!(
        message.contains("nothing was changed") && message.contains("check the address"),
        "{message}"
    );

    let error = runner
        .unlock(&LockHolder::default())
        .await
        .expect_err("no server answers");

    assert_eq!(error.kind(), "server-not-answering");
}
