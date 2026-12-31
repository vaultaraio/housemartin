//! Turns the options that name a server into a runner, so that every command that needs a server
//! reads them in the same way.

use std::future::Future;
use std::time::Duration;

use clickhouse::Client;
use hyper_util::client::legacy::Client as HyperClient;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use serde::Serialize;

use crate::command_line::CommandLine;
use crate::command_line::arguments::ServerOptions;
use crate::command_line::error::CommandLineError;
use crate::{Runner, Source};

const URL_VARIABLE: &str = "HOUSEMARTIN_URL";
const USER_VARIABLE: &str = "HOUSEMARTIN_USER";
const DATABASE_VARIABLE: &str = "HOUSEMARTIN_DATABASE";
const CLUSTER_VARIABLE: &str = "HOUSEMARTIN_CLUSTER";
const PASSWORD_VARIABLE: &str = "HOUSEMARTIN_PASSWORD";
const DEFAULT_URL: &str = "http://localhost:8123";

// These two are the values of the client's own default in `clickhouse` 0.15.3, and must follow it.
const TCP_KEEP_ALIVE: Duration = Duration::from_secs(60);
const POOL_IDLE_TIMEOUT: Duration = Duration::from_secs(2);

/// The server that a command works on, as the command prints it.
#[derive(Debug, Serialize)]
pub(super) struct Server {
    pub(super) url: String,
    pub(super) database: Option<String>,
    pub(super) cluster: Option<String>,
}

impl CommandLine {
    /// Makes the runner of a command that needs a server, and says which server its options name.
    pub(super) fn runner(
        &self,
        options: &ServerOptions,
        source: Source,
    ) -> Result<(Server, Runner), CommandLineError> {
        let typed_or_variable = |typed: &Option<String>, variable| match typed {
            Some(value) => Ok(Some(value.clone())),
            None => self.environment.variable(variable),
        };
        let url = typed_or_variable(&options.url, URL_VARIABLE)?
            .unwrap_or_else(|| DEFAULT_URL.to_owned());
        // The refusal of another scheme repeats the whole address, and its query can hold a secret,
        // so both of these checks come before it. The credentials come first, so that no message
        // names a part of an address that holds a password.
        if holds_credentials(&url) {
            return Err(CommandLineError::CredentialsInAddress);
        }
        let names = names_beside_database(&url);
        if !names.is_empty() {
            return Err(CommandLineError::ParameterInAddress { names });
        }
        let client = if url.starts_with("http://") {
            // A plain client reads no root certificate, so a machine without any can use `http://`.
            let mut connector = HttpConnector::new();
            connector.set_keepalive(Some(TCP_KEEP_ALIVE));
            Client::with_http_client(
                HyperClient::builder(TokioExecutor::new())
                    .pool_idle_timeout(POOL_IDLE_TIMEOUT)
                    .build(connector),
            )
        } else if url.starts_with("https://") {
            // `Client::default()` of `clickhouse` 0.15.3 panics when the system gives no root
            // certificate that can be used, so look first.
            let mut roots = rustls::RootCertStore::empty();
            roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
            if roots.is_empty() {
                return Err(CommandLineError::NoRootCertificates);
            }
            Client::default()
        } else {
            return Err(CommandLineError::UnsupportedScheme { url });
        };
        let mut client = client.with_url(&url);
        if let Some(user) = typed_or_variable(&options.user, USER_VARIABLE)? {
            client = client.with_user(user);
        }
        if let Some(database) = typed_or_variable(&options.database, DATABASE_VARIABLE)? {
            client = client.with_database(database);
        }
        if let Some(password) = self.password(options, &url)? {
            client = client.with_password(password);
        }
        // The address can name a database too, so ask the client which one it will use.
        let database = client.database().map(str::to_owned);
        let mut runner = Runner::new(client, source, self.build.clone());
        // An empty name is no name, so that a variable that is set to nothing names no cluster.
        let cluster =
            typed_or_variable(&options.cluster, CLUSTER_VARIABLE)?.filter(|name| !name.is_empty());
        if let Some(cluster) = &cluster {
            runner = runner.with_cluster(cluster);
        }
        let server = Server {
            url,
            database,
            cluster,
        };
        Ok((server, runner))
    }

    /// The password for the server at `url`: the answer of a person when `--ask-password` was
    /// typed, and otherwise the variable.
    fn password(
        &self,
        options: &ServerOptions,
        url: &str,
    ) -> Result<Option<String>, CommandLineError> {
        if !options.ask_password {
            return self.environment.variable(PASSWORD_VARIABLE);
        }
        if !(self.terminal.is_interactive)() {
            return Err(CommandLineError::NotATerminal);
        }
        (self.terminal.ask_hidden)(&format!("Password for {url}: "))
            .map(Some)
            .map_err(|error| CommandLineError::PasswordNotRead { error })
    }
}

/// Whether the address holds a user name or a password, before its host or in its query, where the
/// HTTP interface of the server reads them too.
fn holds_credentials(url: &str) -> bool {
    url.contains('@')
        || parameter_names(url).any(|name| {
            let name = percent_decode(name);
            // The server takes both names in any letter case when it checks who asks (measured on
            // ClickHouse 27.1.1.785).
            name.eq_ignore_ascii_case(b"user") || name.eq_ignore_ascii_case(b"password")
        })
}

/// The names of the parameters of an address other than `database`, as they were typed. The client
/// reads only `database` from the query, and it sends nothing else of the query to the server.
fn names_beside_database(url: &str) -> Vec<String> {
    parameter_names(url)
        .filter(|name| percent_decode(name) != b"database")
        .map(str::to_owned)
        .collect()
}

/// The name of each parameter in the query of an address, as it was typed. A `?` that stands
/// behind a `#` starts a query here too, so that a password there is not missed.
fn parameter_names(url: &str) -> impl Iterator<Item = &str> {
    let query = url.split_once('?').map_or("", |(_, query)| query);
    let query = query.split_once('#').map_or(query, |(query, _)| query);
    query
        .split('&')
        .filter(|parameter| !parameter.is_empty())
        .map(|parameter| {
            parameter
                .split_once('=')
                .map_or(parameter, |(name, _)| name)
        })
}

/// Reads the percent escapes of a name in a query, because the server does so before it compares
/// the name, and so does the client (`clickhouse` 0.15.3). A `%` with two hex digits behind it is
/// one byte, and everything else stays as it was typed.
fn percent_decode(name: &str) -> Vec<u8> {
    let hex_digit = |byte: u8| {
        char::from(byte)
            .to_digit(16)
            .and_then(|digit| u8::try_from(digit).ok())
    };
    let mut decoded = Vec::with_capacity(name.len());
    let mut rest = name.as_bytes();
    while let [first, after_first @ ..] = rest {
        if let [b'%', high, low, after_escape @ ..] = rest
            && let (Some(high), Some(low)) = (hex_digit(*high), hex_digit(*low))
        {
            decoded.push(high * 16 + low);
            rest = after_escape;
        } else {
            decoded.push(*first);
            rest = after_first;
        }
    }
    decoded
}

/// Waits for one call of the library on a runtime that lives for that call.
pub(super) fn wait_for<T>(call: impl Future<Output = T>) -> Result<T, CommandLineError> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| CommandLineError::RuntimeNotStarted { error })?;
    Ok(runtime.block_on(call))
}
