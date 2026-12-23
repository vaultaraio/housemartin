//! The applied migrations of a ledger. A listing compares them with the source, and a down
//! chooses from them.

use crate::ledger::{Applied, LedgerState, MigrationState};
use crate::migration::Version;

/// One applied migration of a ledger.
#[derive(Debug, Clone, Copy)]
pub(super) struct AppliedMigration<'a> {
    pub(super) version: Version,
    pub(super) state: &'a MigrationState,
    /// What its latest `applied` or `adopted` row holds.
    pub(super) row: &'a Applied,
}

impl<'a> AppliedMigration<'a> {
    /// `None` when the migration is pending.
    fn new(version: Version, state: &'a MigrationState) -> Option<Self> {
        state.applied().map(|row| Self {
            version,
            state,
            row,
        })
    }

    /// The migration of this version, if the ledger holds it as applied.
    pub(super) fn find(ledger: &'a LedgerState, version: Version) -> Option<Self> {
        Self::new(version, ledger.migrations().get(&version)?)
    }
}

/// Every applied migration, in version order.
pub(super) fn applied_migrations(
    ledger: &LedgerState,
) -> impl DoubleEndedIterator<Item = AppliedMigration<'_>> + Clone {
    ledger
        .migrations()
        .iter()
        .filter_map(|(version, state)| AppliedMigration::new(*version, state))
}
