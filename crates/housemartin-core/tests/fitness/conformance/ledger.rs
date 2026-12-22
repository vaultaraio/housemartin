//! What a case in `ledger/` holds: the rows of a ledger and the state they give. Also how the
//! core's state is compared with it.

use housemartin_core::{
    AttemptStatement, LedgerRow, LedgerState, MigrationState, Section, StatementState, Version,
};
use serde::Deserialize;

/// The file `ledger.json` of a case.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LedgerFile {
    rows: Vec<Row>,
}

/// One row of `ledger.json`. A key that is absent holds the default of its type.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Row {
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

impl LedgerFile {
    /// The rows as the core takes them, in the order of the file.
    pub(super) fn into_rows(self) -> Vec<LedgerRow> {
        self.rows.into_iter().map(LedgerRow::from).collect()
    }
}

impl From<Row> for LedgerRow {
    fn from(row: Row) -> Self {
        Self {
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

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ExpectedLedger {
    migrations: Vec<ExpectedMigration>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpectedMigration {
    version: u64,
    name: String,
    // Without this attribute a case that leaves the key out reads as `null`.
    #[serde(deserialize_with = "Option::deserialize")]
    applied: Option<ExpectedApplied>,
    partly_applied: bool,
    partly_reverted: bool,
    attempt: Vec<ExpectedStatement>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpectedApplied {
    checksum: String,
    down: Vec<String>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpectedStatement {
    section: ExpectedSection,
    position: u32,
    state: ExpectedStatementState,
    // Without this attribute a case that leaves the key out reads as `null`.
    #[serde(deserialize_with = "Option::deserialize")]
    text: Option<String>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum ExpectedSection {
    Up,
    Down,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum ExpectedStatementState {
    Done,
    ToSendAgain,
    WaitingForAPerson,
}

impl From<&LedgerState> for ExpectedLedger {
    fn from(state: &LedgerState) -> Self {
        Self {
            migrations: state
                .migrations()
                .iter()
                .map(|(version, migration)| ExpectedMigration::new(*version, migration))
                .collect(),
        }
    }
}

impl ExpectedMigration {
    fn new(version: Version, migration: &MigrationState) -> Self {
        Self {
            version: version.get(),
            name: migration.name().to_string(),
            applied: migration.applied().map(|applied| ExpectedApplied {
                checksum: applied.checksum().to_string(),
                down: applied.down().to_vec(),
            }),
            partly_applied: migration.is_partly_applied(),
            partly_reverted: migration.is_partly_reverted(),
            attempt: migration
                .attempt()
                .iter()
                .map(ExpectedStatement::from)
                .collect(),
        }
    }
}

impl From<&AttemptStatement> for ExpectedStatement {
    fn from(statement: &AttemptStatement) -> Self {
        Self {
            section: match statement.section() {
                Section::Up => ExpectedSection::Up,
                Section::Down => ExpectedSection::Down,
            },
            position: statement.position(),
            state: match statement.state() {
                StatementState::Done => ExpectedStatementState::Done,
                StatementState::ToSendAgain => ExpectedStatementState::ToSendAgain,
                StatementState::WaitingForAPerson => ExpectedStatementState::WaitingForAPerson,
            },
            text: statement.text().map(str::to_string),
        }
    }
}

pub(super) fn state_problems(state: &LedgerState, expected: &ExpectedLedger) -> Vec<String> {
    let mut problems = Vec::new();
    let actual = ExpectedLedger::from(state);
    if actual != *expected {
        problems.push(format!("expected {expected:?}, got {actual:?}"));
    }
    problems
}
