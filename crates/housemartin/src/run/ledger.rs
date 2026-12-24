//! The ledger on the server: its database, its table, how its rows are read, and how one row is
//! written with the next sequence number.

use clickhouse::Row;
use clickhouse::sql::Identifier;
use housemartin_core::{LedgerRow, LedgerState, RowKind};
use serde::{Deserialize, Serialize};

use super::error::{LockHolder, RunError, request_failed};
use super::lock::{self, StepError};
use super::{LockedRun, Target};

const CREATE_TABLE: &str = "CREATE TABLE IF NOT EXISTS ?.ledger (
    seq UInt64,
    at DateTime64(3, 'UTC') DEFAULT now64(3),
    kind LowCardinality(String),
    format UInt16,
    version UInt64,
    name String,
    section LowCardinality(String),
    position UInt32,
    text String,
    checksum String,
    down Array(String),
    ran Bool,
    error_code UInt32,
    message String,
    elapsed_ms UInt32,
    user LowCardinality(String) DEFAULT currentUser(),
    build LowCardinality(String),
    label String
)
ENGINE = MergeTree
ORDER BY seq";

/// Asks first whether the database exists, because `CREATE DATABASE IF NOT EXISTS` fails for an
/// account with no right to create a database, even when a person has already created it.
pub(super) async fn create_database(target: Target<'_>) -> Result<(), RunError> {
    let purpose = "create the ledger's database";
    let existing: u64 = target
        .client
        .query("SELECT count() FROM system.databases WHERE name = ?")
        .bind(target.database)
        .fetch_one()
        .await
        .map_err(request_failed(purpose))?;
    if existing == 0 {
        target
            .client
            .query("CREATE DATABASE IF NOT EXISTS ?")
            .bind(Identifier(target.database))
            .execute()
            .await
            .map_err(request_failed(purpose))?;
    }
    Ok(())
}

async fn create_table(target: Target<'_>) -> Result<(), RunError> {
    target
        .client
        .query(CREATE_TABLE)
        .bind(Identifier(target.database))
        .execute()
        .await
        .map_err(request_failed("create the ledger's table"))
}

/// The columns that a rule reads. Keep the fields in the order of the `SELECT`: a client with
/// validation turned off reads the columns by position.
#[derive(Row, Deserialize)]
struct StoredRow {
    seq: u64,
    kind: String,
    format: u16,
    version: u64,
    name: String,
    section: String,
    position: u32,
    text: String,
    checksum: String,
    down: Vec<String>,
    ran: bool,
}

/// Reads the whole ledger, in no order: the core sorts the rows.
async fn read(target: Target<'_>) -> Result<Vec<LedgerRow>, RunError> {
    let rows: Vec<StoredRow> = target
        .client
        .query(
            "SELECT seq, kind, format, version, name, section, position, text, checksum, down, ran \
             FROM ?.ledger",
        )
        .bind(Identifier(target.database))
        .fetch_all()
        .await
        .map_err(request_failed("read the ledger"))?;
    Ok(rows
        .into_iter()
        .map(|row| LedgerRow {
            sequence_number: row.seq,
            kind: row.kind,
            format: row.format,
            version: row.version,
            name: row.name,
            section: row.section,
            position: row.position,
            text: row.text,
            checksum: row.checksum,
            down: row.down,
            ran: row.ran,
        })
        .collect())
}

/// Reads the ledger and has the core check it. It creates nothing: when the ledger's database or
/// its table does not exist, the result is the state of a ledger with no row.
pub(super) async fn read_state(target: Target<'_>) -> Result<LedgerState, RunError> {
    let rows = match read(target).await {
        Err(RunError::RequestFailed { error, .. }) if error.is_unknown_table_or_database() => {
            Vec::new()
        }
        rows => rows?,
    };
    Ok(LedgerState::read(rows)?)
}

/// The columns that a run writes. The server fills in `at` and `user` from their defaults.
#[derive(Default, Row, Serialize)]
pub(super) struct NewRow {
    pub(super) seq: u64,
    pub(super) kind: &'static str,
    pub(super) format: u16,
    pub(super) version: u64,
    pub(super) name: String,
    pub(super) section: &'static str,
    pub(super) position: u32,
    pub(super) text: String,
    pub(super) checksum: String,
    pub(super) down: Vec<String>,
    pub(super) ran: bool,
    pub(super) error_code: u32,
    pub(super) message: String,
    pub(super) elapsed_ms: u32,
    pub(super) build: String,
    pub(super) label: String,
}

/// Writes the rows of one run. Each gets the next sequence number and is written once.
pub(super) struct LedgerWriter<'a> {
    pub(super) target: Target<'a>,
    /// What the lock of this run says.
    holder: &'a LockHolder,
    format: u16,
    build: &'a str,
    label: &'a str,
    /// The sequence number of the last row of the ledger, or 0 when it has none.
    last: u64,
}

impl<'a> LedgerWriter<'a> {
    /// Creates the table if it is missing, reads the whole ledger and has the core check it. Only
    /// the run that holds the lock may call it.
    pub(super) async fn open(run: LockedRun<'a>) -> Result<(Self, LedgerState), RunError> {
        let target = run.runner.target();
        create_table(target).await?;
        let rows = read(target).await?;
        let writer = Self::after(&rows, run);
        let state = LedgerState::read(rows)?;
        Ok((writer, state))
    }

    /// The writer of the run that read `rows` under the lock. Its first row takes the number after
    /// the highest one read, or 1 when the ledger has no row.
    fn after(rows: &[LedgerRow], run: LockedRun<'a>) -> Self {
        let LockedRun { runner, holder } = run;
        Self {
            target: runner.target(),
            holder,
            format: runner.source.settings().format() as u16,
            build: &runner.build,
            label: &runner.label,
            last: rows
                .iter()
                .map(|row| row.sequence_number)
                .max()
                .unwrap_or(0),
        }
    }

    /// A row of this run about a migration, or about the target with version 0 and no name. The
    /// other columns hold the default of their type.
    pub(super) fn row(&self, kind: RowKind, version: u64, name: &str) -> NewRow {
        NewRow {
            kind: kind.name(),
            format: self.format,
            version,
            name: name.to_string(),
            build: self.build.to_string(),
            label: self.label.to_string(),
            ..NewRow::default()
        }
    }

    /// Writes one row and returns its sequence number. It writes nothing when the lock is no
    /// longer the one of this run.
    pub(super) async fn write(&mut self, mut row: NewRow) -> Result<u64, StepError> {
        lock::check(self.target, self.holder).await?;
        row.seq = self.last + 1;
        // The name needs no escaping. It comes from the settings or from the caller of the runner,
        // and one rule checks both: only ASCII letters, digits and underscores.
        let table = format!("`{}`.ledger", self.target.database);
        let mut insert = self
            .target
            .client
            .insert_unescaped::<NewRow>(&table)
            .await?
            .with_setting("async_insert", "0");
        insert.write(&row).await?;
        insert.end().await?;
        self.last = row.seq;
        Ok(row.seq)
    }
}

/// Turns what stopped the write of a row into the error of the run. Do not use it for the row of
/// an outcome: its error for a lost lock names no statement to resolve.
pub(super) fn row_not_written(purpose: &'static str) -> impl FnOnce(StepError) -> RunError {
    move |error| match error {
        StepError::LockLost(lost) => lost.into_error(None),
        StepError::Request(error) => request_failed(purpose)(error),
    }
}
