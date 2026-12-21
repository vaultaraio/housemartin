//! Captures how a real ClickHouse server reads each probe in `conformance/captures/probes.json`,
//! and writes the answers to `answers.json` beside it. Run it with `just capture` against a
//! throwaway server whose address is in `CLICKHOUSE_HOST` and `CLICKHOUSE_HTTP_PORT`. It makes a
//! scratch database, `housemartin_capture`, and drops it again. Every probe is sent with the
//! request settings that the probe names, and with the server's own settings otherwise.

mod server;

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use serde::{Deserialize, Serialize};

use server::{CaptureError, Server};

/// The scratch database that table probes run in. The command refuses to run if it exists.
const DATABASE: &str = "housemartin_capture";

/// The tables of the scratch database: a plain one, one named like the keyword `FORMAT`, one with
/// a column named like it, one named like the keyword `VALUES`, one whose column reads some values
/// as raw text, and one whose column reads a quote as a delimiter.
const TABLES: [(&str, &str); 6] = [
    ("t", "s String"),
    ("`format`", "s String"),
    ("f", "`format` String"),
    ("`values`", "s String"),
    ("d", "v Dynamic"),
    ("dt", "v Date"),
];

/// Reads every row of every scratch table as text, so a probe's effect can be compared. The
/// function `toValidUTF8` keeps a byte that is not UTF-8 from breaking the answer.
const READ_ROWS: &str = "SELECT toValidUTF8(s) AS s FROM t UNION ALL \
    SELECT toValidUTF8(s) FROM `format` UNION ALL \
    SELECT toValidUTF8(`format`) FROM f UNION ALL \
    SELECT toValidUTF8(s) FROM `values` UNION ALL \
    SELECT toValidUTF8(toString(v)) FROM d UNION ALL \
    SELECT toString(v) FROM dt FORMAT JSONEachRow";

/// Makes the server write every row that an asynchronous insert still holds, so that the rows
/// that are read afterward are the rows that the probe led to, and no later probe gets them.
const FLUSH_ASYNC_INSERTS: &str = "SYSTEM FLUSH ASYNC INSERT QUEUE";

/// Settings that make the 64-bit numbers and the tuples of the token list plain JSON.
const TOKEN_SETTINGS: &str =
    "output_format_json_quote_64bit_integers=0&output_format_json_named_tuples_as_objects=1";

/// What the file of probes holds. The checks that the file is well formed are in the test that
/// reads it, so unknown fields are ignored here.
#[derive(Deserialize)]
struct ProbeFile {
    probes: Vec<Probe>,
    sweep: Sweep,
}

#[derive(Deserialize)]
struct Probe {
    name: String,
    sql: String,
    #[serde(default)]
    table: bool,
    #[serde(default)]
    request_settings: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct Sweep {
    sql: String,
}

/// The answer to one probe. The test that reads the answers refuses a field that it does not know.
#[derive(Serialize)]
struct Answer {
    name: String,
    sql: String,
    table: bool,
    request_settings: BTreeMap<String, String>,
    status: u16,
    code: Option<u32>,
    body: String,
    tokens: Vec<Token>,
    rows: Option<Vec<String>>,
}

/// A token as the server's own lexer reads it, with byte offsets into the SQL of the probe.
#[derive(Deserialize, Serialize)]
struct Token {
    begin: u64,
    end: u64,
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Deserialize)]
struct TokenRow {
    tokens: Vec<Token>,
}

#[derive(Deserialize)]
struct Row {
    s: String,
}

/// The answer to the sweep.
#[derive(Serialize)]
struct SweepAnswer {
    sql: String,
    status: u16,
    code: Option<u32>,
    body: String,
}

fn probe_paths() -> (PathBuf, PathBuf) {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../conformance/captures");
    (folder.join("probes.json"), folder.join("answers.json"))
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            say(&format!("capture failed: {error}"));
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), CaptureError> {
    let server = Server::from_environment()?;
    let (probes_path, answers_path) = probe_paths();
    let file_error = |path: &PathBuf| {
        let path = path.display().to_string();
        move |source| CaptureError::File { path, source }
    };
    let probes = fs::read_to_string(&probes_path).map_err(file_error(&probes_path))?;
    let probes: ProbeFile =
        serde_json::from_str(&probes).map_err(|source| CaptureError::BadJson {
            what: "the file of probes".to_string(),
            source,
        })?;

    let version = server.ask("the version", "", "SELECT version()")?;
    let captured = server.ask("the date", "", "SELECT today()")?;
    let database_count = server.ask(
        "the check for the scratch database",
        "",
        &format!("SELECT count() FROM system.databases WHERE name = '{DATABASE}'"),
    )?;
    if database_count.trim() != "0" {
        return Err(CaptureError::DatabaseExists { name: DATABASE });
    }
    server.ask(
        "the scratch database",
        "",
        &format!("CREATE DATABASE {DATABASE}"),
    )?;
    let result = capture_all(&server, &probes);
    let dropped = server.ask(
        "dropping the scratch database",
        "",
        &format!("DROP DATABASE {DATABASE}"),
    );
    let (answers, sweep) = result?;
    dropped?;

    let text = render(version.trim(), captured.trim(), &answers, &sweep)?;
    fs::write(&answers_path, text).map_err(file_error(&answers_path))
}

fn capture_all(
    server: &Server,
    probes: &ProbeFile,
) -> Result<(Vec<Answer>, SweepAnswer), CaptureError> {
    let database_query = format!("database={DATABASE}");
    for (table, columns) in TABLES {
        server.ask(
            "a scratch table",
            &database_query,
            &format!("CREATE TABLE {table} ({columns}) ENGINE = Memory"),
        )?;
    }
    let mut answers = Vec::new();
    for probe in &probes.probes {
        answers.push(capture(server, probe, &database_query)?);
        say(&format!("captured {}", probe.name));
    }
    let reply = server.send("", &probes.sweep.sql)?;
    let sweep = SweepAnswer {
        sql: probes.sweep.sql.clone(),
        status: reply.status,
        code: reply.code,
        body: reply.body,
    };
    Ok((answers, sweep))
}

/// Sends one probe and takes its answer, its tokens and, for a probe with a table, the rows it
/// left, which are then removed so that the next probe starts from empty tables.
fn capture(server: &Server, probe: &Probe, database_query: &str) -> Result<Answer, CaptureError> {
    let request_settings = probe.request_settings.clone();
    let query = query_string(probe.table.then_some(DATABASE), &request_settings);
    let reply = server.send(&query, &probe.sql)?;
    let rows = if probe.table {
        server.ask(
            "flushing the asynchronous inserts",
            database_query,
            FLUSH_ASYNC_INSERTS,
        )?;
        let rows = read_rows(server, database_query)?;
        for (table, _) in TABLES {
            server.ask(
                "emptying a scratch table",
                database_query,
                &format!("TRUNCATE TABLE {table}"),
            )?;
        }
        Some(rows)
    } else {
        None
    };
    let tokens = read_tokens(server, &probe.name, &probe.sql)?;
    Ok(Answer {
        name: probe.name.clone(),
        sql: probe.sql.clone(),
        table: probe.table,
        request_settings,
        status: reply.status,
        code: reply.code,
        body: reply.body,
        tokens,
        rows,
    })
}

/// The query string of a request: the database, if the probe runs in one, then each setting.
fn query_string(database: Option<&str>, settings: &BTreeMap<String, String>) -> String {
    database
        .map(|name| format!("database={name}"))
        .into_iter()
        .chain(
            settings
                .iter()
                .map(|(name, value)| format!("{}={}", encode(name), encode(value))),
        )
        .collect::<Vec<_>>()
        .join("&")
}

/// Writes a setting's name or value so that it holds nothing a URL gives a meaning to.
fn encode(text: &str) -> String {
    text.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.') {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

/// The rows of the scratch tables, sorted.
fn read_rows(server: &Server, database_query: &str) -> Result<Vec<String>, CaptureError> {
    let text = server.ask("reading the scratch tables", database_query, READ_ROWS)?;
    let mut rows = Vec::new();
    for line in text.lines() {
        let row: Row = serde_json::from_str(line).map_err(|source| CaptureError::BadJson {
            what: "the rows of the scratch tables".to_string(),
            source,
        })?;
        rows.push(row.s);
    }
    rows.sort();
    Ok(rows)
}

/// The tokens of `sql` as the server's own lexer reads them.
fn read_tokens(server: &Server, name: &str, sql: &str) -> Result<Vec<Token>, CaptureError> {
    let hex: String = sql.bytes().map(|byte| format!("{byte:02x}")).collect();
    let request = format!("SELECT tokenizeQuery(unhex('{hex}')) AS tokens FORMAT JSONEachRow");
    let what = format!("the tokens of the probe {name}");
    let text = server.ask(&what, TOKEN_SETTINGS, &request)?;
    let row: TokenRow = serde_json::from_str(text.trim())
        .map_err(|source| CaptureError::BadJson { what, source })?;
    Ok(row.tokens)
}

/// The text of `answers.json`: the header on its own lines, then one answer on each line, so that
/// a new capture gives a diff that a person can read.
fn render(
    server: &str,
    captured: &str,
    answers: &[Answer],
    sweep: &SweepAnswer,
) -> Result<String, CaptureError> {
    let mut lines = Vec::new();
    for answer in answers {
        lines.push(format!("    {}", to_json(&answer.name, answer)?));
    }
    Ok(format!(
        "{{\n  \"server\": {},\n  \"captured\": {},\n  \"answers\": [\n{}\n  ],\n  \"sweep\": {}\n}}\n",
        to_json("the version", &server)?,
        to_json("the date", &captured)?,
        lines.join(",\n"),
        to_json("the sweep", sweep)?,
    ))
}

fn to_json<T: Serialize + ?Sized>(what: &str, value: &T) -> Result<String, CaptureError> {
    serde_json::to_string(value).map_err(|source| CaptureError::BadJson {
        what: what.to_string(),
        source,
    })
}

fn say(message: &str) {
    if writeln!(io::stderr(), "{message}").is_err() {
        // Nothing can be said about a terminal that cannot be written to.
    }
}
