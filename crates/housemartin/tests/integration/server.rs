//! The server that the tests run against. Its address comes from the environment, so that each
//! machine can point the tests at its own.

use clickhouse::Client;

fn client() -> Client {
    let host = required("CLICKHOUSE_HOST");
    let port = required("CLICKHOUSE_HTTP_PORT");
    Client::default()
        .with_url(format!("http://{host}:{port}"))
        .with_user("default")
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
