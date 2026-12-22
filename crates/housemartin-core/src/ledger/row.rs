//! One row of a ledger: the raw data that the caller gives, and what the row says once it is
//! checked against its kind.

use alloc::string::String;
use alloc::vec::Vec;
use core::num::NonZeroU32;

use super::error::LedgerError;
use crate::migration::{Checksum, Version};

/// One row of a ledger as data: the eleven columns that a rule of the format reads. Every value
/// is allowed here, and [`LedgerState::read`](super::LedgerState::read) judges it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct LedgerRow {
    /// The column `seq`, which puts the rows in order.
    pub sequence_number: u64,
    /// What the row records, such as `started`.
    pub kind: String,
    /// The format version that the row was written under.
    pub format: u16,
    /// The version of the migration, or 0 on a row about the target.
    pub version: u64,
    /// The name of the migration.
    pub name: String,
    /// `up` or `down` on a row about a statement.
    pub section: String,
    /// The place of the statement in its section, counted from 1.
    pub position: u32,
    /// The text of the statement, on a `started` row.
    pub text: String,
    /// The checksum of the migration, on an `applied` or `adopted` row.
    pub checksum: String,
    /// The statements of the down, on an `applied` or `adopted` row. It is empty when the
    /// migration is irreversible.
    pub down: Vec<String>,
    /// The column `ran`: a person's answer on a `resolved` row, true when the statement ran.
    pub ran: bool,
}

/// The up or the down part of a migration. The up sorts before the down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Section {
    /// The statements that make the change.
    Up,
    /// The statements that undo it.
    Down,
}

impl Section {
    fn named(name: &str) -> Option<Self> {
        match name {
            "up" => Some(Self::Up),
            "down" => Some(Self::Down),
            _ => None,
        }
    }
}

/// What the latest row of a statement says about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StatementState {
    /// The server answered it with no error, or a person said that it ran.
    Done,
    /// It did not run, so it is sent again.
    ToSendAgain,
    /// Nothing proves whether it ran, so a person has to say.
    WaitingForAPerson,
}

/// A row that fits its kind and is about a migration or about one of its statements.
pub(super) struct MigrationRow {
    pub(super) version: Version,
    pub(super) name: String,
    pub(super) change: Change,
}

/// What a row changes about its migration.
pub(super) enum Change {
    Statement {
        section: Section,
        position: NonZeroU32,
        state: StatementState,
        /// Only a `started` row gives the text of its statement.
        text: Option<String>,
    },
    Applied {
        checksum: Checksum,
        down: Vec<String>,
    },
    Reverted,
}

impl LedgerRow {
    /// Checks the format version of the row, then its kind, then whether it fits its kind, and
    /// gives what it says about a migration. That is `None` for a row about the target.
    pub(super) fn check(self) -> Result<Option<MigrationRow>, LedgerError> {
        let sequence_number = self.sequence_number;
        if self.format != 1 {
            return Err(LedgerError::UnknownRowFormat {
                sequence_number,
                value: self.format,
            });
        }
        let place = Section::named(&self.section).zip(NonZeroU32::new(self.position));
        let statement = |state, text| {
            place.map(|(section, position)| Change::Statement {
                section,
                position,
                state,
                text,
            })
        };
        let change = match self.kind.as_str() {
            "started" if self.text.is_empty() => None,
            "started" => statement(StatementState::WaitingForAPerson, Some(self.text)),
            "finished" => statement(StatementState::Done, None),
            "refused" => statement(StatementState::ToSendAgain, None),
            "unknown" => statement(StatementState::WaitingForAPerson, None),
            "resolved" if self.ran => statement(StatementState::Done, None),
            "resolved" => statement(StatementState::ToSendAgain, None),
            "applied" | "adopted" if self.down.iter().any(String::is_empty) => None,
            "applied" | "adopted" => {
                Checksum::from_hex(&self.checksum).map(|checksum| Change::Applied {
                    checksum,
                    down: self.down,
                })
            }
            "reverted" => Some(Change::Reverted),
            // Version 0 is no migration, so only a row about the target holds it.
            "unlocked" if self.version == 0 => return Ok(None),
            "unlocked" => None,
            _ => {
                return Err(LedgerError::UnknownRowKind {
                    sequence_number,
                    value: self.kind,
                });
            }
        };
        let (Some(version), Some(change)) = (Version::new(self.version), change) else {
            return Err(LedgerError::BadRow { sequence_number });
        };
        Ok(Some(MigrationRow {
            version,
            name: self.name,
            change,
        }))
    }
}
