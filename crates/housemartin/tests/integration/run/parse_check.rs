//! The parse check against a real server: nothing is sent when the server cannot parse a statement,
//! a resolve gets past one in a stored down, and a long `INSERT` is checked without its data.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::num::NonZeroU64;
use std::time::Duration;

use housemartin::{DownCommand, Resolution, RunError, Section, StatementToResolve, UpCommand};

use crate::server;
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
        message.contains("no migration statement was sent")
            && message.contains("Check the SQL")
            && message.contains("max_query_size")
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
        message.contains("Check the SQL")
            && !message.contains("resolve")
            && !message.contains("by hand"),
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
    assert!(
        message.contains("statement 2 of the down of migration 1")
            && !message.contains("resolve")
            && !message.contains("by hand"),
        "{message}"
    );
    let RunError::DownInterrupted { error, .. } = error else {
        panic!("expected an interrupted down, got {error}");
    };
    let RunError::StatementNotParsed {
        version,
        section,
        position,
        ..
    } = *error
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

// With one request per connection, the relay can drop a real reply or just its body.
fn relay(listener: TcpListener, lose: usize, keep_headers: bool) -> io::Result<Vec<String>> {
    let mut checks = Vec::new();
    let timeout = Some(Duration::from_secs(10));
    loop {
        let (mut client, _) = listener.accept()?;
        client.set_read_timeout(timeout)?;
        let mut reader = BufReader::new(&client);
        let mut headers = String::new();
        while !headers.ends_with("\r\n\r\n") {
            if reader.read_line(&mut headers)? == 0 {
                return Ok(checks);
            }
        }
        let size = headers
            .lines()
            .find_map(|line| {
                line.to_ascii_lowercase()
                    .strip_prefix("content-length: ")?
                    .parse()
                    .ok()
            })
            .ok_or_else(|| io::Error::other("missing request length"))?;
        let mut body = vec![0; size];
        reader.read_exact(&mut body)?;
        let mut upstream = TcpStream::connect(server::address())?;
        upstream.set_read_timeout(timeout)?;
        upstream.write_all(headers.as_bytes())?;
        upstream.write_all(&body)?;
        let mut reply = Vec::new();
        upstream.read_to_end(&mut reply)?;
        if body.starts_with(b"EXPLAIN AST ") {
            checks.push(String::from_utf8(body).map_err(io::Error::other)?);
            if checks.len() == lose {
                if keep_headers {
                    let end = reply
                        .windows(4)
                        .position(|part| part == b"\r\n\r\n")
                        .ok_or_else(|| io::Error::other("missing response headers"))?;
                    client.write_all(&reply[..end + 4])?;
                }
                continue;
            }
        }
        client.write_all(&reply)?;
    }
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_lost_parse_response_ends_the_check() {
    let target = Target::new().await;
    let without_data = format!("INSERT INTO {}.t VALUES", target.data);
    let insert = format!("{without_data} ('{}')", "x".repeat(4096));
    let source = target.source(&[(
        "0001_seed.sql",
        format!("{insert};\n-- housemartin:irreversible\n"),
    )]);
    for (lose, keep_headers) in [(1, false), (1, true), (2, false)] {
        let listener = TcpListener::bind("127.0.0.1:0").expect("the relay needs a free port");
        let address = listener.local_addr().expect("the relay has an address");
        let task = std::thread::spawn(move || relay(listener, lose, keep_headers));
        let client = target
            .client
            .clone()
            .with_url(format!("http://{address}"))
            .with_header("Connection", "close")
            .with_setting("max_query_size", "1024");
        let result = housemartin::runner!(client, source.clone())
            .dry_run_up(UpCommand::All)
            .await;
        drop(TcpStream::connect(address).expect("an empty connection ends the relay"));
        let checks = task
            .join()
            .expect("the relay ran")
            .expect("requests reached the server");
        assert_eq!(checks.len(), lose);
        assert_eq!(checks[0], format!("EXPLAIN AST {insert}"));
        if lose == 2 {
            assert_eq!(checks[1], format!("EXPLAIN AST {without_data}"));
        }
        let error = result.expect_err("a missing answer must stop the check");
        assert_eq!(error.kind(), "request-failed");
        let RunError::RequestFailed { error: request, .. } = &error else {
            panic!("expected a failed parse request, got {error}");
        };
        assert_eq!(request.error_code, 0);
        let message = error.to_string();
        assert!(
            message.contains("statement 1 of the up of migration 1"),
            "{message}"
        );
        assert_eq!(message.contains("Max query size exceeded"), lose == 2);
        assert!(
            message.contains(if keep_headers {
                "Code: 62"
            } else {
                "network error"
            }),
            "{message}"
        );
        assert!(!message.contains("resolve") && !message.contains("by hand"));
        assert!(!target.has_database(&target.ledger).await);
    }
}
