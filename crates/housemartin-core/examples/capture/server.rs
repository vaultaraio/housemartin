//! The connection to the server: a request over HTTP made by hand, and what can go wrong with it.

use std::env;
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

#[derive(Debug, thiserror::Error)]
pub(super) enum CaptureError {
    #[error("the environment variable {name} is not set; it holds {holds}")]
    MissingVariable {
        name: &'static str,
        holds: &'static str,
    },
    #[error("CLICKHOUSE_HTTP_PORT is {value:?}, which is not a port number")]
    BadPort { value: String },
    #[error("cannot talk to the server at {address}: {source}")]
    Connection {
        address: String,
        #[source]
        source: io::Error,
    },
    #[error("the server's reply is not an HTTP reply")]
    BadReply,
    #[error("{what} failed with HTTP status {status}: {body}")]
    Refused {
        what: String,
        status: u16,
        body: String,
    },
    #[error(
        "the database {name} already exists on this server; use a server without it, or drop it if it is a leftover of an earlier capture"
    )]
    DatabaseExists { name: &'static str },
    #[error("cannot read or write the JSON of {what}: {source}")]
    BadJson {
        what: String,
        #[source]
        source: serde_json::Error,
    },
    #[error("cannot read or write {path}: {source}")]
    File {
        path: String,
        #[source]
        source: io::Error,
    },
}

/// What the server said to one request.
pub(super) struct Reply {
    pub(super) status: u16,
    pub(super) code: Option<u32>,
    pub(super) body: String,
}

/// A server that speaks HTTP, found through the environment.
pub(super) struct Server {
    host: String,
    port: u16,
    user: Option<String>,
    password: Option<String>,
}

impl Server {
    pub(super) fn from_environment() -> Result<Self, CaptureError> {
        let required =
            |name, holds| env::var(name).map_err(|_| CaptureError::MissingVariable { name, holds });
        let host = required("CLICKHOUSE_HOST", "the address of the server")?;
        let port = required("CLICKHOUSE_HTTP_PORT", "the port of its HTTP interface")?;
        Ok(Self {
            host,
            port: port
                .parse()
                .map_err(|_| CaptureError::BadPort { value: port })?,
            user: env::var("CLICKHOUSE_USER").ok(),
            password: env::var("CLICKHOUSE_PASSWORD").ok(),
        })
    }

    /// Sends `body` as one request with the settings in `query` and reads the whole reply. The
    /// request is HTTP/1.0, so the reply is not chunked and ends when the server closes.
    pub(super) fn send(&self, query: &str, body: &str) -> Result<Reply, CaptureError> {
        let address = format!("{}:{}", self.host, self.port);
        let connection_error = |source| CaptureError::Connection {
            address: address.clone(),
            source,
        };
        let header = |name: &str, value: &Option<String>| {
            value
                .as_ref()
                .map(|value| format!("{name}: {value}\r\n"))
                .unwrap_or_default()
        };
        let request = format!(
            "POST /?{query} HTTP/1.0\r\nHost: {address}\r\nContent-Length: {}\r\n{}{}\r\n",
            body.len(),
            header("X-ClickHouse-User", &self.user),
            header("X-ClickHouse-Key", &self.password),
        );

        let mut stream = TcpStream::connect(&address).map_err(connection_error)?;
        stream
            .set_read_timeout(Some(Duration::from_secs(120)))
            .map_err(connection_error)?;
        stream
            .write_all(request.as_bytes())
            .map_err(connection_error)?;
        stream
            .write_all(body.as_bytes())
            .map_err(connection_error)?;
        let mut reply = Vec::new();
        stream.read_to_end(&mut reply).map_err(connection_error)?;
        parse_reply(&reply)
    }

    /// Sends a request that must succeed, and gives the text of the reply.
    pub(super) fn ask(&self, what: &str, query: &str, body: &str) -> Result<String, CaptureError> {
        let reply = self.send(query, body)?;
        if reply.status == 200 {
            Ok(reply.body)
        } else {
            Err(CaptureError::Refused {
                what: what.to_string(),
                status: reply.status,
                body: reply.body,
            })
        }
    }
}

/// Splits an HTTP reply into its status, the exception code in its headers and its body. The
/// headers carry the machine's host name, so no other header is kept.
fn parse_reply(reply: &[u8]) -> Result<Reply, CaptureError> {
    let split = reply
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or(CaptureError::BadReply)?;
    let head = String::from_utf8_lossy(&reply[..split]);
    let mut lines = head.lines();
    let status = lines
        .next()
        .and_then(|line| line.split(' ').nth(1))
        .and_then(|status| status.parse().ok())
        .ok_or(CaptureError::BadReply)?;
    let code = lines
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.eq_ignore_ascii_case("x-clickhouse-exception-code"))
        .and_then(|(_, value)| value.trim().parse().ok());
    Ok(Reply {
        status,
        code,
        body: String::from_utf8_lossy(&reply[split + 4..]).into_owned(),
    })
}
