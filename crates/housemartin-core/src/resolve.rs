//! The rule of `resolve`: which statement of a ledger a person may resolve.

use super::ledger::{LedgerState, MigrationState};
use super::migration::{Section, Version};

/// Names the statement that a person resolves: the three values that an error gives for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StatementToResolve {
    /// The version of the migration.
    pub version: u64,
    /// The section of the statement.
    pub section: Section,
    /// The place of the statement in its section, counted from 1.
    pub position: u32,
}

impl StatementToResolve {
    /// The migration of this statement, when a person may resolve the statement.
    ///
    /// A person may resolve a statement that is in the attempt of its migration, whatever its
    /// state, and a statement of the stored down of an applied migration. Every other statement
    /// is refused.
    ///
    /// # Errors
    ///
    /// [`ResolveError::StatementNotResolvable`] when the ledger holds no such statement to
    /// resolve.
    pub fn migration_in(self, ledger: &LedgerState) -> Result<&MigrationState, ResolveError> {
        Version::new(self.version)
            .and_then(|version| ledger.migrations().get(&version))
            .filter(|migration| self.is_in_attempt_of(migration) || self.is_in_down_of(migration))
            .ok_or(ResolveError::StatementNotResolvable {
                version: self.version,
                section: self.section,
                position: self.position,
            })
    }

    fn is_in_attempt_of(self, migration: &MigrationState) -> bool {
        migration.attempt().iter().any(|statement| {
            statement.section() == self.section && statement.position() == self.position
        })
    }

    /// A pending migration has no stored down.
    fn is_in_down_of(self, migration: &MigrationState) -> bool {
        self.section == Section::Down
            && migration.applied().is_some_and(|applied| {
                applied
                    .down()
                    .iter()
                    .zip(1_u32..)
                    .any(|(_, position)| position == self.position)
            })
    }
}

/// Why a statement cannot be resolved.
///
/// The text of a message is for people and may change. [`ResolveError::kind`] is the error's
/// stable name in the format.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ResolveError {
    /// The ledger holds no such statement to resolve.
    #[error(
        "the ledger holds no statement {position} of the {} of migration {version} to resolve; take the version, the section and the position from the error that named the statement",
        .section.name()
    )]
    StatementNotResolvable {
        /// The version that was given.
        version: u64,
        /// The section that was given.
        section: Section,
        /// The position that was given.
        position: u32,
    },
}

impl ResolveError {
    /// The error's stable kind name: `statement-not-resolvable`.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::StatementNotResolvable { .. } => "statement-not-resolvable",
        }
    }
}
