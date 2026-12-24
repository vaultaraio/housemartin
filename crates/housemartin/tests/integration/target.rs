//! What one test works on: a ledger database and a data database, and for some tests a database
//! user, with names of their own, so that tests can run at the same time and a test that failed
//! earlier cannot disturb a later run.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use clickhouse::{Client, Row};
use housemartin::{LedgerRow, LedgerState, LockHolder, Source, UpCommand};
use serde::Deserialize;
use tokio::task::JoinHandle;

use super::server::{address, client};

/// A row of the ledger with every column apart from `at`, whose value no test can know.
#[derive(Debug, Clone, PartialEq, Eq, Row, Deserialize)]
pub(super) struct StoredRow {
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
    pub(super) user: String,
    pub(super) build: String,
    pub(super) label: String,
}

impl StoredRow {
    /// The same row as one about a statement.
    pub(super) fn statement(self, section: &str, position: u32, text: &str) -> Self {
        Self {
            section: section.into(),
            position,
            text: text.into(),
            ..self
        }
    }
}

/// What every row that one runner writes holds alike.
pub(super) struct Written {
    user: String,
    build: String,
    label: String,
}

impl Written {
    /// A row about a migration or about the target. Every column that is not given holds the default
    /// of its type.
    pub(super) fn row(&self, seq: u64, kind: &str, version: u64, name: &str) -> StoredRow {
        StoredRow {
            seq,
            kind: kind.into(),
            format: 1,
            version,
            name: name.into(),
            section: String::new(),
            position: 0,
            text: String::new(),
            checksum: String::new(),
            down: Vec::new(),
            ran: false,
            error_code: 0,
            message: String::new(),
            elapsed_ms: 0,
            user: self.user.clone(),
            build: self.build.clone(),
            label: self.label.clone(),
        }
    }
}

/// The sequence number, kind, position and text of a row.
pub(super) fn row(seq: u64, kind: &str, position: u32, text: &str) -> (u64, String, u32, String) {
    (seq, kind.into(), position, text.into())
}

/// The comment of a lock that a test takes by hand, as another run would have written it.
pub(super) const LOCK_BY_HAND: &str = r#"{"user":"someone","since":"2026-01-02 03:04:05.006","build":"another 1.0","label":"by hand"}"#;

/// Who [`LOCK_BY_HAND`] says holds the lock.
pub(super) fn holder_by_hand() -> LockHolder {
    LockHolder {
        user: "someone".into(),
        since: "2026-01-02 03:04:05.006".into(),
        build: "another 1.0".into(),
        label: "by hand".into(),
    }
}

/// The build that `runner!` gives in these tests.
pub(super) fn macro_build() -> String {
    format!("housemartin {}", env!("CARGO_PKG_VERSION"))
}

/// What no other test, and no other run of the tests, puts in a name.
fn unique() -> String {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let nanoseconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_else(|error| panic!("the clock is before 1970: {error}"))
        .as_nanos();
    format!(
        "{}_{nanoseconds}_{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

pub(super) struct Target {
    pub(super) client: Client,
    pub(super) ledger: String,
    pub(super) data: String,
    /// Kept for `drop`, which must not call anything that can panic.
    address: String,
}

impl Target {
    /// Makes the names and creates the data database. The run under test creates the other one.
    pub(super) async fn new() -> Self {
        let unique = unique();
        let target = Self {
            client: client(),
            ledger: format!("hm_ledger_{unique}"),
            data: format!("hm_data_{unique}"),
            address: address(),
        };
        target
            .execute(&format!("CREATE DATABASE {}", target.data))
            .await;
        target
    }

    /// A source whose settings name this target's ledger database, with these migration files.
    pub(super) fn source(&self, files: &[(&str, String)]) -> Source {
        let settings = format!("ledger_database = \"{}\"\n", self.ledger);
        let mut all = BTreeMap::from([(String::from("housemartin.toml"), settings.into_bytes())]);
        for (name, text) in files {
            all.insert((*name).to_string(), text.clone().into_bytes());
        }
        Source::read(all).unwrap_or_else(|error| panic!("the test's source is refused: {error}"))
    }

    /// Sends one statement of the test itself.
    pub(super) async fn execute(&self, sql: &str) {
        self.client
            .query_raw(sql)
            .with_setting("mutations_sync", "2")
            .execute()
            .await
            .unwrap_or_else(|error| panic!("the test cannot run {sql}: {error}"));
    }

    pub(super) async fn value<T>(&self, sql: &str) -> T
    where
        T: clickhouse::RowOwned + clickhouse::RowRead,
    {
        self.client
            .query_raw(sql)
            .fetch_one()
            .await
            .unwrap_or_else(|error| panic!("the test cannot read {sql}: {error}"))
    }

    /// The rows of the ledger in the order of their sequence numbers.
    pub(super) async fn rows(&self) -> Vec<StoredRow> {
        let sql = format!(
            "SELECT seq, kind, format, version, name, section, position, text, checksum, down, ran, \
             error_code, message, elapsed_ms, user, build, label FROM {}.ledger ORDER BY seq",
            self.ledger
        );
        self.client
            .query_raw(&sql)
            .fetch_all()
            .await
            .unwrap_or_else(|error| panic!("the test cannot read the ledger: {error}"))
    }

    /// The rows with `elapsed_ms` set to 0, because how long a statement takes is up to the server.
    pub(super) async fn rows_without_times(&self) -> Vec<StoredRow> {
        let mut rows = self.rows().await;
        for row in &mut rows {
            row.elapsed_ms = 0;
        }
        rows
    }

    /// Runs an up of these files that must succeed.
    pub(super) async fn up(&self, files: &[(&str, String)]) {
        housemartin::runner!(self.client.clone(), self.source(files))
            .up(UpCommand::All)
            .await
            .unwrap_or_else(|error| panic!("the up fails: {error}"));
    }

    /// The rows after the first `skipped` ones, each as [`row`] gives it.
    pub(super) async fn rows_after(&self, skipped: usize) -> Vec<(u64, String, u32, String)> {
        self.rows()
            .await
            .into_iter()
            .skip(skipped)
            .map(|row| (row.seq, row.kind, row.position, row.text))
            .collect()
    }

    /// What the rows of a runner with this build and label hold alike, as the server sees it.
    pub(super) async fn written_by(&self, build: impl Into<String>, label: &str) -> Written {
        Written {
            user: self.value("SELECT currentUser()").await,
            build: build.into(),
            label: label.into(),
        }
    }

    /// The state that the core reads from the rows of the ledger.
    pub(super) async fn state(&self) -> LedgerState {
        let rows = self.rows().await.into_iter().map(|row| LedgerRow {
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
        });
        LedgerState::read(rows.collect())
            .unwrap_or_else(|error| panic!("the core refuses the ledger: {error}"))
    }

    pub(super) async fn has_database(&self, database: &str) -> bool {
        let sql = format!("SELECT count() FROM system.databases WHERE name = '{database}'");
        self.value::<u64>(&sql).await == 1
    }

    pub(super) async fn has_table(&self, database: &str, table: &str) -> bool {
        let sql = format!(
            "SELECT count() FROM system.tables WHERE database = '{database}' AND name = '{table}'"
        );
        self.value::<u64>(&sql).await == 1
    }

    pub(super) async fn has_lock(&self) -> bool {
        self.has_table(&self.ledger, "lock").await
    }

    /// Takes the lock as another run would, with this comment.
    pub(super) async fn lock_by_hand(&self, comment: &str) {
        let ledger = &self.ledger;
        self.execute(&format!("CREATE DATABASE IF NOT EXISTS {ledger}"))
            .await;
        self.execute(&format!(
            "CREATE TABLE {ledger}.lock (held UInt8) ENGINE = Null COMMENT '{comment}'"
        ))
        .await;
    }

    pub(super) async fn lock_comment(&self) -> String {
        self.value(&format!(
            "SELECT comment FROM system.tables WHERE database = '{}' AND name = 'lock'",
            self.ledger
        ))
        .await
    }

    /// Puts a lock with this comment in the place of the one that is there.
    pub(super) async fn replace_lock(&self, comment: &str) {
        self.execute(&format!(
            "REPLACE TABLE {}.lock (held UInt8) ENGINE = Null COMMENT '{comment}'",
            self.ledger
        ))
        .await;
    }

    pub(super) async fn drop_lock(&self) {
        self.execute(&format!("DROP TABLE {}.lock", self.ledger))
            .await;
    }

    /// Makes the server take 2 s to write each row of this kind to the ledger. The row can be read
    /// in that time (checked on ClickHouse 27.1.1.785 on 24 December 2026).
    pub(super) async fn slow_rows_of_kind(&self, kind: &str) {
        let ledger = &self.ledger;
        self.execute(&format!(
            "CREATE MATERIALIZED VIEW {ledger}.slow ENGINE = Null \
             AS SELECT sleepEachRow(2) AS slept FROM {ledger}.ledger WHERE kind = '{kind}'"
        ))
        .await;
    }

    /// Waits until the ledger shows a row of this kind while `run` is going on.
    pub(super) async fn wait_for_row<T>(&self, run: &JoinHandle<T>, kind: &str) {
        let ledger = &self.ledger;
        let count = format!("SELECT count() FROM {ledger}.ledger WHERE kind = '{kind}'");
        self.wait_for(run, &count).await;
    }

    /// Waits until the query, which counts something, gives more than 0 while `run` is going on.
    pub(super) async fn wait_for<T>(&self, run: &JoinHandle<T>, count: &str) {
        for _ in 0..500 {
            if self.value::<u64>(count).await > 0 {
                return;
            }
            assert!(!run.is_finished(), "the run ended before: {count}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("waited 10 s in vain for: {count}");
    }
}

/// Drops the databases when a test ends, also when it fails, with requests written by hand, because
/// `drop` is not an async function and cannot use the client. Nothing here may panic: a second panic
/// while a failed test unwinds ends the whole test process.
impl Drop for Target {
    fn drop(&mut self) {
        for database in [&self.ledger, &self.data] {
            // A database that stays behind must not fail a test.
            send_by_hand(
                &self.address,
                &format!("DROP DATABASE IF EXISTS {database}"),
            )
            .ok();
        }
    }
}

/// A database user of one test, with no right until the test grants one.
pub(super) struct DatabaseUser {
    pub(super) name: String,
    /// Kept for `drop`, which must not call anything that can panic.
    address: String,
}

impl DatabaseUser {
    /// Creates the user through the client of `target`.
    pub(super) async fn new(target: &Target) -> Self {
        Self::identified(target, "NOT IDENTIFIED").await
    }

    /// Creates a user that must give this password.
    pub(super) async fn with_password(target: &Target, password: &str) -> Self {
        Self::identified(target, &format!("IDENTIFIED BY '{password}'")).await
    }

    /// Creates a user with no password and the rights that a run needs on the ledger's database of
    /// `target`, apart from `DROP TABLE`.
    pub(super) async fn of_a_run(target: &Target) -> Self {
        let user = Self::new(target).await;
        for right in [
            format!("CREATE TABLE, SELECT, INSERT ON {}.*", target.ledger),
            String::from("TABLE ENGINE ON MergeTree"),
            String::from("TABLE ENGINE ON Null"),
        ] {
            target
                .execute(&format!("GRANT {right} TO {}", user.name))
                .await;
        }
        user
    }

    /// Lets the user drop a table of the ledger's database of `target`, as a release does.
    pub(super) async fn may_drop_the_lock(&self, target: &Target) {
        target
            .execute(&format!(
                "GRANT DROP TABLE ON {}.* TO {}",
                target.ledger, self.name
            ))
            .await;
    }

    async fn identified(target: &Target, identification: &str) -> Self {
        // The guard is made first, so the user is also dropped when the server created it and the
        // request still failed.
        let user = Self {
            name: format!("hm_user_{}", unique()),
            address: address(),
        };
        target
            .execute(&format!("CREATE USER {} {identification}", user.name))
            .await;
        user
    }
}

impl Drop for DatabaseUser {
    fn drop(&mut self) {
        // A user that stays behind must not fail a test.
        send_by_hand(&self.address, &format!("DROP USER IF EXISTS {}", self.name)).ok();
    }
}

fn send_by_hand(address: &str, sql: &str) -> std::io::Result<()> {
    let limit = Duration::from_secs(5);
    let mut stream = address
        .to_socket_addrs()?
        .find_map(|found| TcpStream::connect_timeout(&found, limit).ok())
        .ok_or(std::io::ErrorKind::NotConnected)?;
    stream.set_write_timeout(Some(limit))?;
    stream.set_read_timeout(Some(limit))?;
    write!(
        stream,
        "POST / HTTP/1.0\r\nContent-Length: {}\r\n\r\n{sql}",
        sql.len()
    )?;
    // The server answers when the statement is over. HTTP/1.0 makes it close the connection after
    // its answer, which ends this read.
    stream.read_to_end(&mut Vec::new())?;
    Ok(())
}
