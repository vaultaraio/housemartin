//! `history` shows every row of the ledger in order, as text for people or as JSON for programs.
//! Both are made from one report, so they cannot disagree.

use std::io::Write;

use serde::Serialize;

use super::server::{Server, wait_for};
use crate::command_line::CommandLine;
use crate::command_line::arguments::HistoryArguments;
use crate::command_line::error::{CommandLineError, write_json, write_result};
use crate::{History, HistoryRow, LockHolder, RowKind, Source};

pub(super) fn history(
    command_line: &CommandLine,
    arguments: &HistoryArguments,
    source: &Source,
    out: &mut dyn Write,
) -> Result<(), CommandLineError> {
    let (server, runner) = command_line.runner(&arguments.server, source.clone())?;
    let history = wait_for(runner.history())??;
    let report = Report::of(&server, &history, arguments.details);
    if arguments.json {
        write_json(out, &report)
    } else {
        write_result(out, format_args!("{}", report.text()))
    }
}

/// Everything that a history says. Its JSON is part of the format.
#[derive(Debug, Serialize)]
struct Report<'a> {
    server: &'a Server,
    current_database: &'a str,
    ledger_database: &'a str,
    revision: Option<String>,
    lock: Option<&'a LockHolder>,
    lock_guarded: bool,
    rows: Vec<Row<'a>>,
}

/// One row as the report shows it. A key that the kind of the row does not use is left out. The
/// statement text, the stored down and the message are left out too, unless the details are asked
/// for.
#[derive(Debug, Serialize)]
struct Row<'a> {
    seq: u64,
    at: &'a str,
    kind: &'a str,
    format: u16,
    user: &'a str,
    build: &'a str,
    label: &'a str,
    version: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    section: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    position: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    query_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    missing_outcome: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    checksum: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ran: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    elapsed_ms: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error_code: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    down: Option<&'a [String]>,
}

impl<'a> Report<'a> {
    fn of(server: &'a Server, history: &'a History, details: bool) -> Self {
        Self {
            server,
            current_database: &history.current_database,
            ledger_database: &history.ledger_database,
            revision: history.revision.as_ref().map(ToString::to_string),
            lock: history.lock_holder.as_ref(),
            lock_guarded: history.lock_guarded,
            rows: history
                .rows
                .iter()
                .map(|entry| Row::of(entry, details))
                .collect(),
        }
    }

    /// The text for people. It may change, and is not part of the format. Every value that is free
    /// text is written with `{:?}`, which quotes it and escapes its control characters, so that no
    /// value can start a new line.
    fn text(&self) -> String {
        let mut lines = vec![format!("server: {:?}", self.server.url)];
        if let Some(database) = &self.server.database {
            lines.push(format!("requested database: {database:?}"));
        }
        lines.push(format!("current database: {:?}", self.current_database));
        lines.push(format!("ledger database: {:?}", self.ledger_database));
        lines.push(format!(
            "ledger revision: {}",
            self.revision.as_deref().unwrap_or("unavailable")
        ));
        lines.push(match self.lock {
            Some(holder) => format!(
                "lock: user {:?} since {:?} UTC, build {:?}, label {:?}, lock ID {:?}",
                holder.user, holder.since, holder.build, holder.label, holder.id
            ),
            None => "lock: none".into(),
        });
        lines.push(format!("lock guarded: {}", self.lock_guarded));
        lines.push("Lock, guard and rows are read separately. A request may still be running. Check status and the target before resolving.".into());
        lines.extend(self.rows.iter().map(Row::text));
        lines.join("\n") + "\n"
    }
}

impl<'a> Row<'a> {
    fn of(entry: &'a HistoryRow, details: bool) -> Self {
        let row = &entry.row;
        let is = |kind: RowKind| row.kind == kind.name();
        let is_started = is(RowKind::Started);
        let is_resolved = is(RowKind::Resolved);
        let has_failed = is(RowKind::Refused) || is(RowKind::Unknown);
        let is_outcome = has_failed || is(RowKind::Finished);
        let is_of_statement = is_started || is_outcome || is_resolved;
        let holds_down = is(RowKind::Applied) || is(RowKind::Adopted);
        let is_unlocked = is(RowKind::Unlocked);
        Self {
            seq: row.sequence_number,
            at: &entry.at,
            kind: &row.kind,
            format: row.format,
            user: &entry.user,
            build: &entry.build,
            label: &entry.label,
            version: row.version,
            name: (!is_unlocked).then_some(&row.name),
            section: is_of_statement.then_some(&row.section),
            position: is_of_statement.then_some(row.position),
            query_id: entry.query_id.as_deref(),
            missing_outcome: is_started.then_some(entry.missing_outcome),
            checksum: holds_down.then_some(&row.checksum),
            ran: is_resolved.then_some(row.ran),
            elapsed_ms: is_outcome.then_some(entry.elapsed_ms),
            error_code: has_failed.then_some(entry.error_code),
            text: (details && is_started).then_some(&row.text),
            message: (details && (has_failed || is_unlocked)).then_some(&entry.message),
            down: (details && holds_down).then_some(&row.down),
        }
    }

    /// The line of the row, with no line end.
    fn text(&self) -> String {
        // The kind needs no quotes: the core refuses a row whose kind is not one of its names.
        let mut fields = vec![
            format!(
                "seq={} {:?} UTC {} format={}",
                self.seq, self.at, self.kind, self.format
            ),
            format!(
                "user={:?} build={:?} label={:?}",
                self.user, self.build, self.label
            ),
            format!("version={}", self.version),
        ];
        if let Some(name) = self.name {
            fields.push(format!("name={name:?}"));
        }
        if let (Some(section), Some(position)) = (self.section, self.position) {
            fields.push(format!("section={section:?} position={position}"));
        }
        if let Some(query_id) = self.query_id {
            fields.push(format!("query_id={query_id:?}"));
        }
        if self.missing_outcome == Some(true) {
            fields.push("no recorded outcome".into());
        }
        if let Some(checksum) = self.checksum {
            fields.push(format!("checksum={checksum:?}"));
        }
        if let Some(ran) = self.ran {
            fields.push(format!("ran={ran}"));
        }
        if let Some(elapsed_ms) = self.elapsed_ms {
            fields.push(format!("elapsed_ms={elapsed_ms}"));
        }
        if let Some(error_code) = self.error_code {
            fields.push(format!("error_code={error_code}"));
        }
        if let Some(text) = self.text {
            fields.push(format!("text={text:?}"));
        }
        if let Some(message) = self.message {
            fields.push(format!("message={message:?}"));
        }
        if let Some(down) = self.down {
            fields.push(format!("down={down:?}"));
        }
        fields.join(" ")
    }
}
