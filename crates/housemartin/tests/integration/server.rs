//! The server that the tests run against. Its address comes from the environment, so that each
//! machine can point the tests at its own.

use clickhouse::Client;

pub(super) fn client() -> Client {
    Client::default()
        .with_url(format!("http://{}", address()))
        .with_user("default")
}

/// A port of this machine where nothing listens.
pub(super) fn free_port() -> u16 {
    // The port is free again as soon as the listener is dropped, so nothing listens on it.
    std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .unwrap_or_else(|error| panic!("this machine has no free port: {error}"))
        .port()
}

/// A client of a port of this machine where nothing listens.
pub(super) fn client_of_no_server() -> Client {
    Client::default().with_url(format!("http://127.0.0.1:{}", free_port()))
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
