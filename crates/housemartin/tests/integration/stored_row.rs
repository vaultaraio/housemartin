//! The rows of the ledger as a test reads and expects them: whole, with every column that a test
//! can know, or as only their sequence number, kind, position and text.

use clickhouse::Row;
use serde::Deserialize;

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
    pub(super) user: String,
    pub(super) build: String,
    pub(super) label: String,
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
