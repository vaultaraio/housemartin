//! The plan of an up. The source is compared with the ledger first, so an up sends nothing when
//! the two disagree. The plan of an adopt is here too: it is an up that sends no statement.

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use super::applied::AppliedMigration;
use super::attempt::{attempt_of, statements_to_send};
use super::{ClosingRow, ListedMigration, Listing, Plan, PlanError, PlannedMigration};
use crate::ledger::{LedgerState, MigrationState};
use crate::migration::{Checksum, Down, Migration, Section, Statement};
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
            migrations: pending_migrations(source, ledger, command, |checksum, down| {
                ClosingRow::Applied { checksum, down }
            }),
            ahead: listing
                .migrations()
                .iter()
                .filter(|migration| migration.is_ahead())
                .map(ListedMigration::version)
                .collect(),
        })
    }

    /// The plan of an up to `version`, recorded as adopted and with no statement to send.
    ///
    /// # Errors
    ///
    /// The reason to refuse that up, then the lowest migration of the plan that is partly applied.
    pub fn adopt(source: &Source, ledger: &LedgerState, version: u64) -> Result<Self, PlanError> {
        let command = UpCommand::To(version);
        // The up gives the refusals and `ahead`. Only the migrations must be made again, as adopted.
        let mut plan = Self::up(source, ledger, command)?;
        plan.migrations = pending_migrations(source, ledger, command, |checksum, down| {
            ClosingRow::Adopted { checksum, down }
        });
        for migration in &mut plan.migrations {
            let state = ledger.migrations().get(&migration.version);
            if state.is_some_and(MigrationState::is_partly_applied) {
                return Err(PlanError::MigrationPartlyApplied {
                    version: migration.version.get(),
                });
            }
            migration.statements.clear();
        }
        Ok(plan)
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
    closing_row: fn(Checksum, Vec<String>) -> ClosingRow,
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
            closing_row: closing_row(file.checksum(), stored_down(file)),
        })
        .collect()
}

/// The down that the closing row of a migration holds, as its file is now.
fn stored_down(file: &Migration) -> Vec<String> {
    match file.down() {
        Down::Statements(statements) => statements
            .iter()
            .map(|statement| statement.text().to_string())
            .collect(),
        Down::Irreversible => Vec::new(),
    }
}
