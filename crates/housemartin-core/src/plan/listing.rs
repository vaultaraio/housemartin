//! Lists every migration of a source and a ledger with its state, and with each reason that an up
//! of everything would be refused because of it. The plan of an up takes its error from this list.

use alloc::collections::BTreeSet;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use super::PlanError;
use super::applied::AppliedMigration;
use super::attempt::{attempt_of, waiting_statements};
use crate::ledger::{LedgerState, MigrationState, StatementState};
use crate::migration::{Migration, Section, Version};
use crate::source::Source;

/// Every migration of a source and a ledger, each with its state. Making it never fails, so it
/// shows the whole picture even when an up is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    migrations: Vec<ListedMigration>,
}

impl Listing {
    /// Lists the migrations of the source and the state of a ledger. It does no input or output.
    #[must_use]
    pub fn of(source: &Source, ledger: &LedgerState) -> Self {
        let versions: BTreeSet<Version> = source
            .migrations()
            .iter()
            .map(Migration::version)
            .chain(ledger.migrations().keys().copied())
            .collect();
        Self {
            migrations: versions
                .into_iter()
                .filter_map(|version| ListedMigration::of(source, ledger, version))
                .collect(),
        }
    }

    /// The migrations in ascending order of version: each one that the source holds, and each one
    /// that the ledger shows as applied or as stopped partway.
    #[must_use]
    pub fn migrations(&self) -> &[ListedMigration] {
        &self.migrations
    }
}

/// Where a migration stands. A migration has exactly one of these: a partly reverted migration is
/// not also listed as applied, and a partly applied one is not also listed as pending.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ListedState {
    /// Applied, and nothing of it has stopped partway.
    Applied,
    /// Applied, and it stopped partway, so the target may hold only part of it.
    PartlyReverted,
    /// Not applied, and it stopped partway, so the target may hold part of it.
    PartlyApplied,
    /// Not applied, and nothing of it has stopped partway.
    Pending,
}

impl ListedState {
    /// The word that the format gives the state.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Applied => "applied",
            Self::PartlyReverted => "partly-reverted",
            Self::PartlyApplied => "partly-applied",
            Self::Pending => "pending",
        }
    }
}

/// One migration of a listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedMigration {
    version: Version,
    name: String,
    file_name: Option<String>,
    state: ListedState,
    reasons: Vec<PlanError>,
    is_ahead: bool,
}

impl ListedMigration {
    /// The migration's version.
    #[must_use]
    pub fn version(&self) -> Version {
        self.version
    }

    /// The name in the ledger when the ledger has the migration, else the name in the source. So
    /// for a pending migration that has a row in the ledger, this can differ from the name that
    /// the plan of an up gives, which is the name in the source.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The name of the migration's file, or `None` when the source holds no file for it.
    #[must_use]
    pub fn file_name(&self) -> Option<&str> {
        self.file_name.as_deref()
    }

    /// Where the migration stands.
    #[must_use]
    pub fn state(&self) -> ListedState {
        self.state
    }

    /// Every reason that an up of every pending migration is refused because of this migration.
    /// These kinds can occur, in this order: `statement-waiting-for-a-person` (one for each such
    /// statement), `migration-partly-reverted`, `applied-migration-changed`,
    /// `applied-migration-missing`, `pending-below-applied` and `done-statement-changed` (one at
    /// most, for the lowest position).
    ///
    /// The first reason in a listing is not always the one that an up reports. The plan takes a
    /// waiting statement of any migration first, and then a partly reverted migration.
    #[must_use]
    pub fn reasons(&self) -> &[PlanError] {
        &self.reasons
    }

    /// Whether this one migration puts the target ahead of the source: it is applied, it has no
    /// file, and no file of the source has a higher version. With a source that holds no
    /// migration, every applied migration puts the target ahead.
    #[must_use]
    pub fn is_ahead(&self) -> bool {
        self.is_ahead
    }

    /// `None` for a migration that is not listed: one with no file that the ledger shows as
    /// pending and not stopped partway.
    fn of(source: &Source, ledger: &LedgerState, version: Version) -> Option<Self> {
        let file = file_of(source, version);
        let in_ledger = ledger.migrations().get(&version);
        let state = state_of(in_ledger);
        let name = match (in_ledger, file) {
            (Some(migration), Ok(_)) => migration.name(),
            (Some(migration), Err(_)) if state != ListedState::Pending => migration.name(),
            (None, Ok(file)) => file.name(),
            (_, Err(_)) => return None,
        };

        let mut reasons = in_ledger.map_or_else(Vec::new, |migration| {
            stopped_partway_reasons(version, migration)
        });
        let mut is_ahead = false;
        match (AppliedMigration::find(ledger, version), file) {
            (Some(applied), Ok(file)) => reasons.extend(changed_file(&applied, file)),
            // This compares places in the source, not versions. A version with no file is never
            // equal to the highest version in the source, so no test could tell `<` from `<=`
            // between them.
            (Some(_), Err(place)) if place < source.migrations().len() => {
                reasons.push(PlanError::AppliedMigrationMissing {
                    version: version.get(),
                    name: name.to_string(),
                });
            }
            (Some(_), Err(_)) => is_ahead = true,
            (None, file) => {
                let file = file.ok();
                reasons.extend(file.and_then(|file| below_applied(ledger, file)));
                reasons.extend(changed_done_statement(ledger, version, file));
            }
        }

        Some(Self {
            version,
            name: name.to_string(),
            file_name: file.ok().map(|file| file.file_name().to_string()),
            state,
            reasons,
            is_ahead,
        })
    }
}

fn state_of(in_ledger: Option<&MigrationState>) -> ListedState {
    let Some(migration) = in_ledger else {
        return ListedState::Pending;
    };
    if migration.is_partly_reverted() {
        ListedState::PartlyReverted
    } else if migration.applied().is_some() {
        ListedState::Applied
    } else if migration.is_partly_applied() {
        ListedState::PartlyApplied
    } else {
        ListedState::Pending
    }
}

/// Why a migration of the ledger that stopped partway refuses an up, whatever the source holds.
fn stopped_partway_reasons(version: Version, migration: &MigrationState) -> Vec<PlanError> {
    let mut reasons: Vec<_> = waiting_statements(version, migration).collect();
    if migration.is_partly_reverted() {
        reasons.push(PlanError::MigrationPartlyReverted {
            version: version.get(),
        });
    }
    reasons
}

/// The file of an applied migration must be the one that was applied.
fn changed_file(applied: &AppliedMigration<'_>, file: &Migration) -> Option<PlanError> {
    (file.checksum() != applied.row.checksum()).then(|| PlanError::AppliedMigrationChanged {
        version: applied.version.get(),
        file: file.file_name().to_string(),
    })
}

/// A pending migration of the source must not come before an applied one.
fn below_applied(ledger: &LedgerState, file: &Migration) -> Option<PlanError> {
    let highest_applied = highest_applied_from(ledger, file.version())?;
    Some(PlanError::PendingBelowApplied {
        version: file.version().get(),
        file: file.file_name().to_string(),
        highest_applied: highest_applied.get(),
    })
}

/// A statement of a pending migration that is done must be in its file as it was sent. The error
/// names the lowest position that is not. A migration with no file has no statement at any
/// position.
fn changed_done_statement(
    ledger: &LedgerState,
    version: Version,
    file: Option<&Migration>,
) -> Option<PlanError> {
    let up = file.map_or_else(Default::default, Migration::up);
    let text_in_file = |position| {
        up.iter()
            .zip(1_u32..)
            .find(|&(_, place)| place == position)
            .map(|(statement, _)| statement.text())
    };
    attempt_of(ledger, version)
        .iter()
        .filter(|statement| {
            statement.section() == Section::Up && statement.state() == StatementState::Done
        })
        .find(|statement| {
            statement
                .text()
                .is_some_and(|sent| text_in_file(statement.position()) != Some(sent))
        })
        .map(|statement| PlanError::DoneStatementChanged {
            version: version.get(),
            position: statement.position(),
        })
}

/// The highest applied version of the ledger, if it is this version or a higher one.
fn highest_applied_from(ledger: &LedgerState, version: Version) -> Option<Version> {
    ledger
        .migrations()
        .range(version..)
        .rev()
        .find(|(_, state)| state.applied().is_some())
        .map(|(version, _)| *version)
}

/// The file of a version in the source. The error is the place where the file would stand among
/// the files, which are in version order.
fn file_of(source: &Source, version: Version) -> Result<&Migration, usize> {
    source
        .migrations()
        .binary_search_by_key(&version, Migration::version)
        .map(|index| &source.migrations()[index])
}
