//! A `history`: a look at every row of the ledger in order, which changes nothing, so that a person
//! can see each attempt as it was recorded, even after a later row changed the state.

use clickhouse::sql::Identifier;
use housemartin_core::{LedgerRow, RowKind};

use super::error::{LockHolder, RunError, request_failed};
use super::ledger::StoredRow;
use super::{LedgerRevision, Runner, Target, ledger, lock, statement};

/// What [`Runner::history`] read: every row of the ledger, with the lock and the guard as they
/// were seen before the rows were read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct History {
    /// The current database, as the server named it at the start of the command.
    pub current_database: String,
    /// The name of the ledger's database in use: the one that was given to the runner, or else
    /// the one that the source's settings name.
    pub ledger_database: String,
    /// Who held the lock, or `None` when no lock was seen.
    pub lock_holder: Option<LockHolder>,
    /// `true` if the guard was seen. An interrupted release or takeover can leave the guard
    /// behind even when the lock is gone.
    pub lock_guarded: bool,
    /// The ledger revision of these rows. It is `None` when there is no ledger, or when its table
    /// could not be identified as the same one before and after the read.
    pub revision: Option<LedgerRevision>,
    /// Every row in sequence order.
    pub rows: Vec<HistoryRow>,
}

/// One row of the ledger with every column. Its statement text, its stored down and its message
/// can hold data that is not for every reader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryRow {
    /// The eleven columns that a rule of the format reads, as the core checked them.
    pub row: LedgerRow,
    /// The server's clock in UTC when the row was written, with milliseconds, such as
    /// `2026-12-30 14:05:09.120`.
    pub at: String,
    /// The server's error code on a `refused` or `unknown` row, or 0 if there is none.
    pub error_code: u32,
    /// The server's message on a `refused` or `unknown` row, and what the cleared lock said on an
    /// `unlocked` row.
    pub message: String,
    /// How long the statement took in milliseconds, as the runner measured it, on a row that
    /// gives its outcome.
    pub elapsed_ms: u32,
    /// The database user that wrote the row.
    pub user: String,
    /// The build of the run that wrote the row.
    pub build: String,
    /// The label of the run that wrote the row.
    pub label: String,
    /// On a `started` row, the query id of its statement. If the statement was never sent, the
    /// server knows no query with this id. `None` on every other row.
    pub query_id: Option<String>,
    /// `true` on a `started` row when the row directly after it is not the outcome of its
    /// statement. It says nothing about whether the statement took effect, and the request may
    /// still be running. `false` on every other row.
    pub missing_outcome: bool,
}

impl Runner {
    /// Reads every row of the ledger in sequence order, each with every column. A `started` row
    /// also has the query id of its statement, and a mark when its outcome is missing. See
    /// [`History`] and [`HistoryRow`] for each value.
    ///
    /// **It changes nothing.** It only reads: it creates no database and no table, takes no lock,
    /// writes no row and sends no statement of a migration, and a lock that is held does not
    /// refuse it. A target with no ledger gives no rows.
    ///
    /// **The target can change during the read.** The runner reads the lock, the guard and the
    /// rows separately, in that order, so a start can lack its outcome while its statement is
    /// still running. Before a [`resolve`](Self::resolve), verify that the run and all its
    /// requests have stopped, check the target and take a fresh [`status`](Self::status).
    ///
    /// The whole ledger is held in memory, with every statement text, stored down and message.
    ///
    /// # What it needs
    ///
    /// The database user needs what a [`status`](Self::status) needs, and `SELECT` on every
    /// column of `ledger`. With only the eleven columns that a rule reads, the read ends with
    /// `request-failed` (code 497, checked on ClickHouse 27.1.1.785 on 30 December 2026).
    ///
    /// # Errors
    ///
    /// [`RunError::ServerNotAnswering`] when the server does not answer,
    /// [`RunError::RequestFailed`] when a required read fails, and [`RunError::Ledger`] for a
    /// ledger that the core refuses. A ledger from another database gives
    /// [`RunError::DatabaseDiffers`] and one without a recognized binding gives
    /// [`RunError::LedgerNotBound`].
    pub async fn history(&self) -> Result<History, RunError> {
        let target = self.target().await?;
        let lock_holder = lock::holder(&target).await?;
        let lock_guarded = lock::is_guarded(&target).await?;
        let (mut rows, revision) =
            LedgerRevision::with_rows(&target, read_history(&target)).await?;
        mark_starts(&mut rows, target.ledger_database);
        Ok(History {
            current_database: target.current_database,
            ledger_database: target.ledger_database.to_string(),
            lock_holder,
            lock_guarded,
            revision,
            rows,
        })
    }
}

// `toString(at)` drops the milliseconds of a whole second when the server sets
// `date_time_64_output_format_cut_trailing_zeros_align_to_groups_of_thousands`, and `%f` gives six
// digits, or three with `formatdatetime_f_prints_scale_number_of_digits`. The first 23 characters
// are the time with three digits in each case (checked on ClickHouse 27.1.1.785 on 30 December
// 2026).
const READ_HISTORY: &str =
    "SELECT seq, kind, format, version, name, section, position, text, checksum, down, ran,
    substring(formatDateTime(at, '%Y-%m-%d %H:%i:%S.%f', 'UTC'), 1, 23) AS at_utc,
    error_code, message, elapsed_ms, user, build, label FROM ?.ledger ORDER BY seq";

/// One row as [`READ_HISTORY`] gives it. Keep the members in the order of the `SELECT`: the client
/// reads a tuple by position.
type RecordedRow = (StoredRow, String, u32, String, u32, String, String, String);

impl From<RecordedRow> for HistoryRow {
    fn from(recorded: RecordedRow) -> Self {
        let (row, at, error_code, message, elapsed_ms, user, build, label) = recorded;
        Self {
            row: row.into(),
            at,
            error_code,
            message,
            elapsed_ms,
            user,
            build,
            label,
            query_id: None,
            missing_outcome: false,
        }
    }
}

/// Reads every column of every row and has the core check the rows. It creates nothing: when the
/// ledger's database or its table does not exist, there is no row.
async fn read_history(target: &Target<'_>) -> Result<(Vec<HistoryRow>, u64), RunError> {
    let answer = target
        .client
        .query(READ_HISTORY)
        .bind(Identifier(target.ledger_database))
        .fetch_all::<RecordedRow>()
        .await
        .map_err(request_failed("read the ledger"));
    let recorded = match answer {
        Err(RunError::RequestFailed { error, .. }) if error.is_unknown_table_or_database() => {
            return Ok((Vec::new(), 0));
        }
        rows => rows?,
    };
    let rows: Vec<HistoryRow> = recorded.into_iter().map(HistoryRow::from).collect();
    // The core takes the rows that it checks and does not give them back, so it gets a copy.
    let rule_columns = rows.iter().map(|entry| entry.row.clone()).collect();
    let (_, last) = ledger::checked(target, rule_columns).await?;
    Ok((rows, last))
}

/// Gives each `started` row the query id of its statement, and marks it when the row directly
/// after it is not its outcome.
fn mark_starts(rows: &mut [HistoryRow], ledger_database: &str) {
    let mut remaining = rows;
    while let Some((entry, rest)) = remaining.split_first_mut() {
        if entry.row.kind == RowKind::Started.name() {
            let start = &entry.row;
            let has_outcome = rest
                .first()
                .is_some_and(|next| is_outcome_of(&next.row, start));
            entry.query_id = Some(statement::query_id(ledger_database, start.sequence_number));
            entry.missing_outcome = !has_outcome;
        }
        remaining = rest;
    }
}

fn is_outcome_of(row: &LedgerRow, start: &LedgerRow) -> bool {
    [RowKind::Finished, RowKind::Unknown, RowKind::Refused]
        .iter()
        .any(|kind| kind.name() == row.kind)
        && row.version == start.version
        && row.section == start.section
        && row.position == start.position
}
