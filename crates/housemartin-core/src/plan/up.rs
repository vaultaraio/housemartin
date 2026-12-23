//! The plan of an up. The source is compared with the ledger first, so an up sends nothing when
//! the two disagree.

use alloc::string::ToString;
use alloc::vec::Vec;

use super::applied::AppliedMigration;
use super::attempt::{attempt_of, statements_to_send};
use super::{ClosingRow, ListedMigration, Listing, Plan, PlanError, PlannedMigration};
use crate::ledger::LedgerState;
use crate::migration::{Down, Migration, Section, Statement};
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
        let listing = Listing::of(source, ledger);
        let reasons = || {
            listing
                .migrations()
                .iter()
                .flat_map(ListedMigration::reasons)
        };
        // The format puts a waiting statement first, and then a partly reverted migration, before
        // any other reason, even one of a lower version.
        let stopped = reasons()
            .find(|reason| matches!(reason, PlanError::StatementWaitingForAPerson { .. }))
            .or_else(|| {
                reasons().find(|reason| matches!(reason, PlanError::MigrationPartlyReverted { .. }))
            });
        if let Some(reason) = stopped {
            return Err(reason.clone());
        }
        check_named_version(source, command)?;
        if let Some(reason) = reasons().next() {
            return Err(reason.clone());
        }
        Ok(Self {
            migrations: pending_migrations(source, ledger, command),
            ahead: listing
                .migrations()
                .iter()
                .filter(|migration| migration.is_ahead())
                .map(ListedMigration::version)
                .collect(),
        })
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
