//! The server that the tests run against. Its address comes from the environment, so that each
//! machine can point the tests at its own.

use clickhouse::Client;
use housemartin::{LockHolder, RunError, Runner, UpCommand};

pub(super) fn client() -> Client {
    Client::default()
        .with_url(format!("http://{}", address()))
        .with_user("default")
}

/// The host and the HTTP port of the server.
pub(super) fn address() -> String {
    let host = required("CLICKHOUSE_HOST");
    let port = required("CLICKHOUSE_HTTP_PORT");
    format!("{host}:{port}")
}

fn required(variable: &str) -> String {
    std::env::var(variable).unwrap_or_else(|error| {
        panic!(
            "cannot read {variable}: {error}. A test that needs a ClickHouse server reads the \
             server's address from CLICKHOUSE_HOST and CLICKHOUSE_HTTP_PORT"
        )
    })
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn gives_its_version() {
    let version = client()
        .query("SELECT version()")
        .fetch_one::<String>()
        .await
        .expect("the server answers a request for its version");
    assert!(!version.is_empty(), "the server gave an empty version");
}

/// This test needs no server, so it runs with the tests that need none.
#[tokio::test]
async fn a_server_that_does_not_answer_ends_the_run_at_its_first_step() {
    // The port is free again as soon as the listener is dropped, so nothing listens on it.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("this machine has a free port")
        .port();
    let nobody = Client::default().with_url(format!("http://127.0.0.1:{port}"));
    let source = housemartin::Source::read(Default::default()).expect("an empty source is valid");
    let runner = Runner::new(nobody, source, "a test");

    let error = runner
        .up(UpCommand::All)
        .await
        .expect_err("no server answers");

    assert_eq!(error.kind(), "server-not-answering");
    let RunError::ServerNotAnswering { error: request } = &error else {
        panic!("expected a server that does not answer, got {error:?}");
    };
    assert_eq!(request.error_code, 0);
    assert!(!request.message.starts_with("Code:"));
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
