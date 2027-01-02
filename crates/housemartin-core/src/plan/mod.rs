//! Works out what an `up`, a `down`, an adopt or a rebuild will do: the statements to send, in
//! order, and the row that closes each migration. The whole plan is made before anything is
//! sent. It also lists every migration of a source and a ledger with its state.

mod applied;
mod attempt;
mod down;
mod error;
mod listing;
mod up;

use alloc::string::String;
use alloc::vec::Vec;

use super::ledger::LedgerState;
use super::migration::{Checksum, Version};
use super::source::Source;

pub use down::DownCommand;
pub use error::PlanError;
pub use listing::{ListedMigration, ListedState, Listing};
pub use up::UpCommand;

/// What an `up`, a `down` or an adopt will do, worked out in full before anything is sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    migrations: Vec<PlannedMigration>,
    ahead: Vec<Version>,
}

impl Plan {
    /// The migrations that the command touches, in the order in which they are carried out:
    /// ascending version for an up or an adopt, descending for a down. It is empty when there is
    /// nothing to do.
    #[must_use]
    pub fn migrations(&self) -> &[PlannedMigration] {
        &self.migrations
    }

    /// The applied migrations that have no file in the source, in ascending order. When there is
    /// one, the target is ahead of the source. The plan of a down holds none, because a down
    /// takes no source.
    #[must_use]
    pub fn ahead(&self) -> &[Version] {
        &self.ahead
    }

    /// Works out what a rebuild will do: a down to 0 that passes an irreversible migration, then
    /// an up of everything.
    ///
    /// # Errors
    ///
    /// `target-protected` unless the target is marked disposable, then a statement that waits for
    /// a person, then a migration that is partly applied.
    pub fn rebuild(source: &Source, ledger: &LedgerState) -> Result<(Self, Self), PlanError> {
        if !ledger.is_disposable() {
            return Err(PlanError::TargetProtected);
        }
        let down = Self::down_of_a_rebuild(ledger)?;
        // That down leaves nothing applied and nothing stopped partway, as in an empty ledger.
        let up = Self::up(source, &LedgerState::default(), UpCommand::All)?;
        Ok((down, up))
    }
}

/// One migration of a plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedMigration {
    version: Version,
    name: String,
    statements: Vec<PlannedStatement>,
    closing_row: ClosingRow,
}

impl PlannedMigration {
    /// The migration's version.
    #[must_use]
    pub fn version(&self) -> Version {
        self.version
    }

    /// The name in the source for an up or an adopt, and the name in the ledger for a down.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The statements to send, in ascending position. It is empty when only the closing row is
    /// left, for an irreversible migration that a rebuild passes, and always in an adopt.
    #[must_use]
    pub fn statements(&self) -> &[PlannedStatement] {
        &self.statements
    }

    /// The row to write after the last statement.
    #[must_use]
    pub fn closing_row(&self) -> &ClosingRow {
        &self.closing_row
    }
}

/// One statement to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedStatement {
    position: u32,
    text: String,
}

impl PlannedStatement {
    /// The place of the statement in its section, counted from 1.
    #[must_use]
    pub fn position(&self) -> u32 {
        self.position
    }

    /// The SQL to send.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }
}

/// The row that records a migration of a plan as applied, as adopted or as reverted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClosingRow {
    /// The row `applied`, which ends a migration of an up.
    Applied {
        /// The checksum of the file.
        checksum: Checksum,
        /// The statements of the down, in order. It is empty when the migration is irreversible.
        down: Vec<String>,
    },
    /// The row `adopted`, which records a migration of an adopt. It holds what `applied` holds.
    Adopted {
        /// The checksum of the file.
        checksum: Checksum,
        /// The statements of the down, in order. It is empty when the migration is irreversible.
        down: Vec<String>,
    },
    /// The row `reverted`, which ends a migration of a down.
    Reverted,
}
