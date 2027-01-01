//! The ledger on the server: its database, its table, and how its rows and its revision are read.
//! A run writes its rows through the ledger writer, which has a file of its own.

use clickhouse::Row;
use clickhouse::sql::Identifier;
use housemartin_core::{LedgerRow, LedgerState};
use serde::{Deserialize, Serialize};

use super::Target;
use super::error::{RunError, request_failed};
use super::revision::LedgerRevision;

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
pub(super) async fn create_table(target: &Target<'_>) -> Result<(), RunError> {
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
pub(super) async fn read_rows(target: &Target<'_>) -> Result<Vec<LedgerRow>, RunError> {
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
