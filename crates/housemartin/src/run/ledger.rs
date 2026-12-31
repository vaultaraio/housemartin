//! The ledger on the server: its database, its table, how its rows and its revision are read, and
//! how one row is written with the next sequence number.

use clickhouse::Row;
use clickhouse::sql::Identifier;
use housemartin_core::{LedgerRow, LedgerState, RowKind};
use serde::{Deserialize, Serialize};

use super::error::{LockHolder, RunError, request_failed};
use super::lock::{self, StepError};
use super::request_error::got_no_answer;
use super::revision::LedgerRevision;
use super::{LockedRun, Target};

#[derive(Debug, PartialEq, Eq, clickhouse::Row, serde::Deserialize)]
pub(super) struct LedgerIdentity {
    current_database: String,
    ledger_uuid: String,
}

pub(super) async fn identify(target: &Target<'_>) -> Result<Option<LedgerIdentity>, RunError> {
    target
        .client
        .query(
            "SELECT currentDatabase() AS current_database, toString(uuid) AS ledger_uuid \
             FROM system.tables WHERE database = ? AND name = 'ledger' AND notEmpty(uuid) LIMIT 1",
        )
        .bind(target.ledger_database)
        .fetch_optional()
        .await
        .map_err(request_failed("identify the ledger"))
}

const TABLE_COLUMNS: &str = " (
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
    label String,
    CONSTRAINT housemartin_database CHECK currentDatabase() = ?
)";

const ONE_SERVER_ENGINE: &str = "
ENGINE = MergeTree
ORDER BY seq
SETTINGS non_replicated_deduplication_window = 10000";

// The path names no shard, so every server of the cluster holds every row. The ID of a server names
// its replica, so no server needs a macro. The window is 100 years, so that the last 10000 inserts
// alone decide whether a repeat of a row is dropped, as on one server.
const CLUSTER_ENGINE: &str = "
ENGINE = ReplicatedMergeTree('/clickhouse/housemartin/{database}/ledger', '{server_uuid}')
ORDER BY seq
SETTINGS replicated_deduplication_window_seconds = 3153600000";

#[derive(Serialize, Deserialize)]
enum DatabaseBinding {
    #[serde(rename = "housemartin:database:v1")]
    Version1(String),
}

/// On one server it asks first whether the database exists, because `CREATE DATABASE IF NOT
/// EXISTS` fails for an account with no right to create a database, even when a person has already
/// created it. On a cluster it does not ask, because a server that was added later lacks the
/// database, and the lock would then be made on the other servers only, where no unlock clears it.
pub(super) async fn create_database(target: &Target<'_>) -> Result<(), RunError> {
    let purpose = "create the ledger's database";
    if target.cluster.is_none() {
        let existing: u64 = target
            .client
            .query("SELECT count() FROM system.databases WHERE name = ?")
            .bind(target.ledger_database)
            .fetch_one()
            .await
            .map_err(request_failed(purpose))?;
        if existing != 0 {
            return Ok(());
        }
    }
    target
        .own_statement("CREATE DATABASE IF NOT EXISTS ?", "")
        .execute()
        .await
        .map_err(request_failed(purpose))
}

#[expect(
    clippy::expect_used,
    reason = "a database name can always be written as a JSON string"
)]
async fn create_table(target: &Target<'_>) -> Result<(), RunError> {
    let binding = DatabaseBinding::Version1(target.current_database.clone());
    let comment = serde_json::to_string(&binding).expect("a database name is written as JSON");
    let engine = match target.cluster {
        None => ONE_SERVER_ENGINE,
        Some(_) => CLUSTER_ENGINE,
    };
    let rest = format!("{TABLE_COLUMNS}{engine}\nCOMMENT ?");
    target
        .own_statement("CREATE TABLE IF NOT EXISTS ?.ledger", &rest)
        .bind(&target.current_database)
        .bind(comment)
        .execute()
        .await
        .map_err(request_failed("create the ledger's table"))
}

/// The engine of the table `ledger`, or `None` when the server shows no such table.
pub(super) async fn read_engine(target: &Target<'_>) -> Result<Option<String>, RunError> {
    target
        .client
        .query("SELECT engine FROM system.tables WHERE database = ? AND name = 'ledger' LIMIT 1")
        .bind(target.ledger_database)
        .fetch_optional::<String>()
        .await
        .map_err(request_failed("read the ledger's engine"))
}

async fn read_comment(target: &Target<'_>) -> Result<Option<String>, RunError> {
    target
        .client
        .query("SELECT comment FROM system.tables WHERE database = ? AND name = 'ledger' LIMIT 1")
        .bind(target.ledger_database)
        .fetch_optional::<String>()
        .await
        .map_err(request_failed("read the ledger's database binding"))
}

/// The server can hide a table from a user who cannot read it. Only a direct read can
/// confirm that the ledger is missing.
pub(super) async fn check_before_lock(target: &Target<'_>) -> Result<(), RunError> {
    let mut comment = read_comment(target).await?;
    if comment.is_none() {
        let answer = target
            .client
            .query("SELECT seq FROM ?.ledger LIMIT 0")
            .bind(Identifier(target.ledger_database))
            .execute()
            .await
            .map_err(request_failed("read the ledger"));
        match answer {
            Err(RunError::RequestFailed { error, .. }) if error.is_unknown_table_or_database() => {
                return Ok(());
            }
            result => result?,
        }
        // A first run may have created the table between the two reads.
        comment = read_comment(target).await?;
    }
    check_binding(target, comment.as_deref())
}

fn check_binding(target: &Target<'_>, comment: Option<&str>) -> Result<(), RunError> {
    let Some(DatabaseBinding::Version1(expected)) = comment
        .and_then(|text| serde_json::from_str(text).ok())
        .filter(|DatabaseBinding::Version1(name)| !name.is_empty())
    else {
        return Err(RunError::LedgerNotBound {
            database: target.ledger_database.to_string(),
            current: target.current_database.clone(),
        });
    };
    if expected != target.current_database {
        return Err(RunError::DatabaseDiffers {
            database: target.ledger_database.to_string(),
            current: target.current_database.clone(),
            expected,
        });
    }
    Ok(())
}

/// The columns that a rule reads. Keep the fields in the order of the `SELECT`: a client with
/// validation turned off reads the columns by position.
#[derive(Row, Deserialize)]
pub(super) struct StoredRow {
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

const READ_LEDGER: &str = "SELECT seq, kind, format, version, name, section, position, text, checksum, down, ran FROM ?.ledger";

/// A visible table comment does not prove that the user can read every column a takeover needs.
pub(super) async fn check_read_access(target: &Target<'_>) -> Result<(), RunError> {
    let answer = target
        .client
        .query(&format!("{READ_LEDGER} LIMIT 0"))
        .bind(Identifier(target.ledger_database))
        .execute()
        .await
        .map_err(request_failed("read the ledger"));
    match answer {
        Err(RunError::RequestFailed { error, .. }) if error.is_unknown_table_or_database() => {
            Ok(())
        }
        result => result,
    }
}

/// Reads the whole ledger, in no order: the core sorts the rows.
async fn read_rows(target: &Target<'_>) -> Result<Vec<LedgerRow>, RunError> {
    let rows: Vec<StoredRow> = target
        .ledger_client
        .query(READ_LEDGER)
        .bind(Identifier(target.ledger_database))
        .fetch_all()
        .await
        .map_err(request_failed("read the ledger"))?;
    Ok(rows.into_iter().map(LedgerRow::from).collect())
}

impl From<StoredRow> for LedgerRow {
    fn from(row: StoredRow) -> Self {
        LedgerRow {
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
        }
    }
}

/// Reads the ledger and has the core check it. It creates nothing: when the ledger's database or
/// its table does not exist, the result is the state of a ledger with no row.
pub(super) async fn read_state(target: &Target<'_>) -> Result<(LedgerState, u64), RunError> {
    let rows = match read_rows(target).await {
        Err(RunError::RequestFailed { error, .. }) if error.is_unknown_table_or_database() => {
            return Ok((LedgerState::default(), 0));
        }
        rows => rows?,
    };
    checked(target, rows).await
}

/// The core checks that sequence numbers start at one and have no gap or repeat, so the
/// number of rows is also the last sequence number.
pub(super) async fn checked(
    target: &Target<'_>,
    rows: Vec<LedgerRow>,
) -> Result<(LedgerState, u64), RunError> {
    check_binding(target, read_comment(target).await?.as_deref())?;
    let last = rows.len() as u64;
    Ok((LedgerState::read(rows)?, last))
}

impl LedgerRevision {
    // A lost reply to the optional identity check must withhold the revision without
    // hiding a readable ledger. Reading the rows and verifying their binding are mandatory.
    async fn ledger_uuid(target: &Target<'_>) -> Option<String> {
        let table = identify(target).await.ok()??;
        (table.current_database == target.current_database).then_some(table.ledger_uuid)
    }

    // One read of the identity is enough: the run holds the lock and has just written row `last`,
    // and writers must stop before a table is replaced. A status holds no lock, so it reads twice.
    pub(super) async fn after_row(target: &Target<'_>, last: u64) -> Option<Self> {
        let uuid = Self::ledger_uuid(target).await?;
        Some(Self { uuid, last })
    }

    pub(super) async fn read(target: &Target<'_>) -> Result<(LedgerState, Option<Self>), RunError> {
        Self::with_rows(target, read_state(target)).await
    }

    // The identity is read before and after the rows. A table that replaces the ledger in between
    // must never give its identity to the old rows, even at the same sequence number.
    pub(super) async fn with_rows<T>(
        target: &Target<'_>,
        read: impl Future<Output = Result<(T, u64), RunError>>,
    ) -> Result<(T, Option<Self>), RunError> {
        let before = Self::ledger_uuid(target).await;
        let (rows, last) = read.await?;
        let revision = match before {
            Some(uuid) if Self::ledger_uuid(target).await.as_ref() == Some(&uuid) => {
                Some(Self { uuid, last })
            }
            _ => None,
        };
        Ok((rows, revision))
    }

    pub(super) async fn check_identity(&self, target: &Target<'_>) -> Result<(), RunError> {
        if Self::ledger_uuid(target).await.as_ref() != Some(&self.uuid) {
            return Err(RunError::LedgerChanged);
        }
        Ok(())
    }
}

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
