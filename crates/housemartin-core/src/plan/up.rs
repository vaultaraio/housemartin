//! The plan of an up. The source is compared with the ledger first, so an up sends nothing when
//! the two disagree.

use alloc::collections::BTreeSet;
use alloc::string::ToString;
use alloc::vec::Vec;

use super::applied::{AppliedMigration, applied_migrations};
use super::attempt::{check_nothing_waits, statements_to_send};
use super::{ClosingRow, Plan, PlanError, PlannedMigration};
use crate::ledger::{AttemptStatement, LedgerState, MigrationState, StatementState};
use crate::migration::{Down, Migration, Section, Statement, Version};
use crate::source::Source;

/// What an up is asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UpCommand {
    /// Apply every pending migration of the source.
    All,
    /// Stop at this version, the version included.
    To(u64),
}

impl Plan {
    /// Works out what an up will send, from the source and the state of the ledger. It does no
    /// input or output.
    ///
    /// # Errors
    ///
    /// The first reason to refuse the up, in this order: a statement that waits for a person, a
    /// migration that is partly reverted, the version of the command, and then each version of
    /// the source and of the ledger in ascending order. The format document has the full rules.
    pub fn up(
        source: &Source,
        ledger: &LedgerState,
        command: UpCommand,
    ) -> Result<Self, PlanError> {
        check_nothing_waits(ledger)?;
        check_nothing_partly_reverted(ledger)?;
        check_named_version(source, command)?;
        check_each_version(source, ledger)?;
        Ok(Self {
            migrations: pending_migrations(source, ledger, command),
            ahead: versions_ahead(source, ledger),
        })
    }
}

fn check_nothing_partly_reverted(ledger: &LedgerState) -> Result<(), PlanError> {
    let partly_reverted = ledger
        .migrations()
        .iter()
        .find(|(_, state)| state.is_partly_reverted());
    match partly_reverted {
        Some((version, _)) => Err(PlanError::MigrationPartlyReverted {
            version: version.get(),
        }),
        None => Ok(()),
    }
}

/// Refuses `up --to` a version that the source does not hold.
fn check_named_version(source: &Source, command: UpCommand) -> Result<(), PlanError> {
    match command {
        UpCommand::To(version)
            if !source
                .migrations()
                .iter()
                .any(|file| file.version().get() == version) =>
        {
            Err(PlanError::VersionNotInSource { version })
        }
        UpCommand::All | UpCommand::To(_) => Ok(()),
    }
}

/// Compares the source with the ledger, one version at a time in ascending order, over every
/// version that either of them holds.
fn check_each_version(source: &Source, ledger: &LedgerState) -> Result<(), PlanError> {
    let versions: BTreeSet<Version> = source
        .migrations()
        .iter()
        .map(Migration::version)
        .chain(ledger.migrations().keys().copied())
        .collect();
    for version in versions {
        match AppliedMigration::find(ledger, version) {
            Some(applied) => check_applied(source, &applied)?,
            None => check_pending(source, ledger, version)?,
        }
    }
    Ok(())
}

/// The file of an applied migration must be the one that was applied. It may be absent only when
/// no file of the source has a higher version.
fn check_applied(source: &Source, applied: &AppliedMigration<'_>) -> Result<(), PlanError> {
    let version = applied.version.get();
    match file_of(source, applied.version) {
        Ok(file) if file.checksum() != applied.row.checksum() => {
            Err(PlanError::AppliedMigrationChanged {
                version,
                file: file.file_name().to_string(),
            })
        }
        // This compares places in the source, not versions. A version with no file is never equal
        // to the highest version in the source, so no test could tell `<` from `<=` between them.
        Err(place) if place < source.migrations().len() => {
            Err(PlanError::AppliedMigrationMissing {
                version,
                name: applied.state.name().to_string(),
            })
        }
        Ok(_) | Err(_) => Ok(()),
    }
}

/// A pending migration of the source must not come before an applied one. A statement of it that
/// is done must be in its file as it was sent.
fn check_pending(source: &Source, ledger: &LedgerState, version: Version) -> Result<(), PlanError> {
    let file = file_of(source, version).ok();
    if let (Some(file), Some(highest_applied)) = (file, highest_applied_from(ledger, version)) {
        return Err(PlanError::PendingBelowApplied {
            version: version.get(),
            file: file.file_name().to_string(),
            highest_applied: highest_applied.get(),
        });
    }
    // A migration with no file has no statement at any position.
    let up = file.map_or_else(Default::default, Migration::up);
    let text_in_file = |position| {
        up.iter()
            .zip(1_u32..)
            .find(|&(_, place)| place == position)
            .map(|(statement, _)| statement.text())
    };
    let changed = attempt_of(ledger, version)
        .iter()
        .filter(|statement| {
            statement.section() == Section::Up && statement.state() == StatementState::Done
        })
        .find(|statement| {
            statement
                .text()
                .is_some_and(|sent| text_in_file(statement.position()) != Some(sent))
        });
    match changed {
        Some(statement) => Err(PlanError::DoneStatementChanged {
            version: version.get(),
            position: statement.position(),
        }),
        None => Ok(()),
    }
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

/// The attempt of a migration, which is empty for one that the ledger does not hold.
fn attempt_of(ledger: &LedgerState, version: Version) -> &[AttemptStatement] {
    ledger
        .migrations()
        .get(&version)
        .map_or_else(Default::default, MigrationState::attempt)
}

/// The migrations of the source that the up applies, in version order.
fn pending_migrations(
    source: &Source,
    ledger: &LedgerState,
    command: UpCommand,
) -> Vec<PlannedMigration> {
    source
        .migrations()
        .iter()
        .filter(|file| match command {
            UpCommand::All => true,
            UpCommand::To(last) => file.version().get() <= last,
        })
        .filter(|file| AppliedMigration::find(ledger, file.version()).is_none())
        .map(|file| PlannedMigration {
            version: file.version(),
            name: file.name().to_string(),
            statements: statements_to_send(
                file.up().iter().map(Statement::text),
                Section::Up,
                attempt_of(ledger, file.version()),
            ),
            closing_row: applied_row(file),
        })
        .collect()
}

/// The row `applied` of a migration as its file is now.
fn applied_row(file: &Migration) -> ClosingRow {
    let down = match file.down() {
        Down::Statements(statements) => statements
            .iter()
            .map(|statement| statement.text().to_string())
            .collect(),
        Down::Irreversible => Vec::new(),
    };
    ClosingRow::Applied {
        checksum: file.checksum(),
        down,
    }
}

/// The applied migrations that have no file in the source, in version order.
fn versions_ahead(source: &Source, ledger: &LedgerState) -> Vec<Version> {
    applied_migrations(ledger)
        .map(|applied| applied.version)
        .filter(|version| file_of(source, *version).is_err())
        .collect()
}

/// The file of a version in the source. The error is the place where the file would stand among
/// the files, which are in version order.
fn file_of(source: &Source, version: Version) -> Result<&Migration, usize> {
    source
        .migrations()
        .binary_search_by_key(&version, Migration::version)
        .map(|index| &source.migrations()[index])
}
