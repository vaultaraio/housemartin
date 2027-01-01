//! How a run writes one row of the ledger with the next sequence number, and reads the row back,
//! because another writer can hold that number.

use clickhouse::Row;
use clickhouse::sql::Identifier;
use housemartin_core::{LedgerState, RowKind};
use serde::{Deserialize, Serialize};

use super::error::{LockHolder, RunError, request_failed};
use super::ledger::{checked, create_table, read_rows};
use super::lock::{self, StepError};
use super::request_error::got_no_answer;
use super::{LockedRun, Target};

/// The columns that a run writes, in the order of the `SELECT` that reads a row back. The server
/// fills in `at` and `user` from their defaults.
#[derive(Default, PartialEq, Row, Serialize, Deserialize)]
pub(super) struct NewRow {
    pub(super) seq: u64,
    pub(super) kind: String,
    pub(super) format: u16,
    pub(super) version: u64,
    pub(super) name: String,
    pub(super) section: String,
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

const READ_ROWS_WITH_NUMBER: &str = "SELECT seq, kind, format, version, name, section, position, \
     text, checksum, down, ran, error_code, message, elapsed_ms, build, label \
     FROM ?.ledger WHERE seq = ?";

/// Writes the rows of one run. Each gets the next sequence number. The server can hold the row of
/// another writer under that number, so the writer reads its row back.
pub(super) struct LedgerWriter<'a> {
    pub(super) target: &'a Target<'a>,
    /// What the lock of this run says.
    holder: &'a LockHolder,
    /// The sequence number of the last row of the ledger, or 0 when it has none.
    last: u64,
}

impl<'a> LedgerWriter<'a> {
    /// Creates the table if it is missing, reads the whole ledger and has the core check it. Only
    /// the run that holds the lock may call it.
    pub(super) async fn open(run: LockedRun<'a>) -> Result<(Self, LedgerState), RunError> {
        create_table(run.target).await?;
        let (state, last) = checked(run.target, read_rows(run.target).await?).await?;
        Ok((Self::new(run, last), state))
    }

    pub(super) fn new(run: LockedRun<'a>, last: u64) -> Self {
        Self {
            target: run.target,
            holder: run.holder,
            last,
        }
    }

    pub(super) fn last_sequence_number(&self) -> u64 {
        self.last
    }

    /// A row of this run about a migration, or about the target with version 0 and no name. The
    /// other columns hold the default of their type.
    pub(super) fn row(&self, kind: RowKind, version: u64, name: &str) -> NewRow {
        NewRow {
            kind: kind.name().to_string(),
            format: self.target.format,
            version,
            name: name.to_string(),
            build: self.target.build.to_string(),
            label: self.target.label.to_string(),
            ..NewRow::default()
        }
    }

    /// Writes one row and returns its sequence number. It writes nothing when the lock is no
    /// longer the one of this run. It reports a lost lock when the server answered the insert and
    /// the ledger does not hold exactly that one row under its number.
    pub(super) async fn write(&mut self, mut row: NewRow) -> Result<u64, StepError> {
        lock::check(self.target, self.holder).await?;
        row.seq = self.last + 1;
        let unanswered = self.send(&row).await?;
        let stored = self
            .target
            .ledger_client
            .query(READ_ROWS_WITH_NUMBER)
            .bind(Identifier(self.target.ledger_database))
            .bind(row.seq)
            .fetch_all::<NewRow>()
            .await;
        match (stored, unanswered) {
            (Ok(stored), _) if stored == std::slice::from_ref(&row) => {
                self.last = row.seq;
                Ok(row.seq)
            }
            // The row can be there when the read failed too, so report the insert as unanswered.
            (_, Some(unanswered)) => Err(unanswered.into()),
            (stored, None) => {
                stored?;
                let lost = lock::found_now(self.target, self.holder).await?;
                Err(StepError::LockLost(lost))
            }
        }
    }

    /// Sends the insert of one row, and again while it may be stored or not, 3 sends at most. In a
    /// table with a deduplication window, the token makes the server store the row once. `Some` is
    /// the error of the last send when no send settled that.
    async fn send(
        &self,
        row: &NewRow,
    ) -> Result<Option<clickhouse::error::Error>, clickhouse::error::Error> {
        let mut unanswered = None;
        for _ in 0..3 {
            match self.insert(row).await {
                Ok(()) => return Ok(None),
                Err(error) if got_no_answer(&error) => unanswered = Some(error),
                Err(error) => return Err(error),
            }
        }
        Ok(unanswered)
    }

    async fn insert(&self, row: &NewRow) -> Result<(), clickhouse::error::Error> {
        // The name needs no escaping. It comes from the settings or from the caller of the runner,
        // and one rule checks both: only ASCII letters, digits and underscores.
        let table = format!("`{}`.ledger", self.target.ledger_database);
        let mut insert = self
            .target
            .ledger_client
            .insert_unescaped::<NewRow>(&table)
            .await?
            .with_setting("async_insert", "0")
            .with_setting("insert_deduplicate", "1")
            .with_setting("insert_deduplication_token", row.seq.to_string());
        insert.write(row).await?;
        insert.end().await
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
