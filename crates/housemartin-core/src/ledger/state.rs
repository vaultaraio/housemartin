//! The state of a ledger: what its rows say about the target and each migration, read in order.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::num::NonZeroU32;

use super::error::LedgerError;
use super::kind::RowKind;
use super::row::{Change, LedgerRow, MigrationRow, StatementState};
use crate::migration::{Checksum, Section, Version};

/// What the rows of a ledger say about the target and about each migration. No row stores it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LedgerState {
    migrations: BTreeMap<Version, MigrationState>,
    is_disposable: bool,
}

impl LedgerState {
    /// Reads the rows of a ledger, which may be given in any order, and works out its state.
    ///
    /// # Errors
    ///
    /// The first problem of the ledger. The rows are checked in order of sequence number, and
    /// each row in this order: its sequence number, its format version, its kind, then whether it
    /// fits its kind. The format document has the full rules.
    pub fn read(mut rows: Vec<LedgerRow>) -> Result<Self, LedgerError> {
        rows.sort_by_key(|row| row.sequence_number);
        let mut state = Self::default();
        let mut rows = rows.into_iter().peekable();
        for expected in 1_u64.. {
            let Some(row) = rows.next() else {
                break;
            };
            if row.sequence_number != expected {
                return Err(LedgerError::SequenceNumberGap { missing: expected });
            }
            // This comes before the checks of the row itself, because two rows with one number
            // have no order between them, and the result must not depend on how they were given.
            if rows
                .peek()
                .is_some_and(|next| next.sequence_number == expected)
            {
                return Err(LedgerError::DuplicateSequenceNumber {
                    sequence_number: expected,
                });
            }
            match RowKind::named(&row.kind) {
                Some(RowKind::Disposable) => state.is_disposable = true,
                Some(RowKind::Protected) => state.is_disposable = false,
                _ => {}
            }
            if let Some(row) = row.check()? {
                state.record(row);
            }
        }
        Ok(state)
    }

    /// The migrations that have a row, in version order.
    #[must_use]
    pub fn migrations(&self) -> &BTreeMap<Version, MigrationState> {
        &self.migrations
    }

    /// Whether the latest mark of the target is `disposable`. A target with no mark is protected.
    #[must_use]
    pub fn is_disposable(&self) -> bool {
        self.is_disposable
    }

    /// Adds what one row says. The rows must come in order of sequence number.
    fn record(&mut self, row: MigrationRow) {
        let migration = self
            .migrations
            .entry(row.version)
            .or_insert_with(|| MigrationState {
                name: String::new(),
                applied: None,
                attempt: Vec::new(),
            });
        migration.name = row.name;
        match row.change {
            Change::Statement {
                section,
                position,
                state,
                text,
            } => migration.record_statement(AttemptStatement {
                section,
                position,
                state,
                text,
            }),
            Change::Applied { checksum, down } => {
                migration.applied = Some(Applied { checksum, down });
                migration.attempt.clear();
            }
            Change::Reverted => {
                migration.applied = None;
                migration.attempt.clear();
            }
        }
    }
}

/// What a ledger says about one migration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationState {
    name: String,
    applied: Option<Applied>,
    /// Sorted by section and then position. Each statement is in it once.
    attempt: Vec<AttemptStatement>,
}

impl MigrationState {
    /// The name on the latest row of the migration.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// What the ledger holds about an applied migration. `None` means that it is pending.
    #[must_use]
    pub fn applied(&self) -> Option<&Applied> {
        self.applied.as_ref()
    }

    /// The statements that have a row since the migration was last applied, adopted or reverted:
    /// the up before the down, each by position.
    #[must_use]
    pub fn attempt(&self) -> &[AttemptStatement] {
        &self.attempt
    }

    /// Whether the migration is pending and a statement of its attempt is done or waiting for a
    /// person, so the target may hold part of it.
    #[must_use]
    pub fn is_partly_applied(&self) -> bool {
        self.applied.is_none() && self.has_stopped_partway()
    }

    /// Whether the migration is applied and a statement of its attempt is done or waiting for a
    /// person, so the target may hold only part of it.
    #[must_use]
    pub fn is_partly_reverted(&self) -> bool {
        self.applied.is_some() && self.has_stopped_partway()
    }

    /// A statement that is to send again did not run, so it does not count.
    fn has_stopped_partway(&self) -> bool {
        self.attempt
            .iter()
            .any(|statement| statement.state != StatementState::ToSendAgain)
    }

    /// Makes the latest row of a statement decide its state, and keeps the latest text.
    fn record_statement(&mut self, latest: AttemptStatement) {
        match self
            .attempt
            .binary_search_by_key(&latest.place(), AttemptStatement::place)
        {
            Ok(index) => {
                let statement = &mut self.attempt[index];
                statement.state = latest.state;
                statement.text = latest.text.or(statement.text.take());
            }
            Err(index) => self.attempt.insert(index, latest),
        }
    }
}

/// What the latest `applied` or `adopted` row of an applied migration holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applied {
    checksum: Checksum,
    down: Vec<String>,
}

impl Applied {
    /// The checksum of the migration as it was applied.
    #[must_use]
    pub fn checksum(&self) -> Checksum {
        self.checksum
    }

    /// The statements of the down, in order. It is empty when the migration is irreversible.
    #[must_use]
    pub fn down(&self) -> &[String] {
        &self.down
    }
}

/// One statement of an attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttemptStatement {
    section: Section,
    position: NonZeroU32,
    state: StatementState,
    text: Option<String>,
}

impl AttemptStatement {
    /// Whether the statement is of the up or of the down.
    #[must_use]
    pub fn section(&self) -> Section {
        self.section
    }

    /// The place of the statement in its section, counted from 1.
    #[must_use]
    pub fn position(&self) -> u32 {
        self.position.get()
    }

    /// What the latest row of the statement says.
    #[must_use]
    pub fn state(&self) -> StatementState {
        self.state
    }

    /// The text of the latest `started` row of the statement in the attempt, if it has one.
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        self.text.as_deref()
    }

    /// What names a statement within its attempt.
    fn place(&self) -> (Section, NonZeroU32) {
        (self.section, self.position)
    }
}
