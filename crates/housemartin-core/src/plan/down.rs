//! The plan of a down. It comes from the ledger alone, so a down still works when the source no
//! longer holds the migration.

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::num::NonZeroU64;

use super::applied::{AppliedMigration, applied_migrations};
use super::attempt::{check_nothing_waits, statements_to_send};
use super::{ClosingRow, Plan, PlanError, PlannedMigration};
use crate::ledger::LedgerState;
use crate::migration::Section;

/// What a down is asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DownCommand {
    /// Revert this many applied migrations, the highest versions first.
    Count(NonZeroU64),
    /// Revert every applied migration with a version above this one. With 0, that is every one.
    To(u64),
}

impl Plan {
    /// Works out what a down will send, from the state of the ledger alone. It takes no source,
    /// because a down sends the statements that the ledger holds. It does no input or output.
    ///
    /// # Errors
    ///
    /// The first reason to refuse the down, in this order: a statement that waits for a person, a
    /// migration that is partly applied, the argument of the command, and then an irreversible
    /// migration among those to revert. The format document has the full rules.
    pub fn down(ledger: &LedgerState, command: DownCommand) -> Result<Self, PlanError> {
        check_nothing_waits(ledger)?;
        check_nothing_partly_applied(ledger)?;
        let migrations = migrations_to_revert(ledger, command)?
            .iter()
            .map(reverted_migration)
            .collect::<Result<_, _>>()?;
        Ok(Self {
            migrations,
            ahead: Vec::new(),
        })
    }
}

fn check_nothing_partly_applied(ledger: &LedgerState) -> Result<(), PlanError> {
    let partly_applied = ledger
        .migrations()
        .iter()
        .find(|(_, state)| state.is_partly_applied());
    match partly_applied {
        Some((version, _)) => Err(PlanError::MigrationPartlyApplied {
            version: version.get(),
        }),
        None => Ok(()),
    }
}

/// The applied migrations that the command chooses, the highest version first. An argument that
/// the applied migrations cannot satisfy is refused.
fn migrations_to_revert(
    ledger: &LedgerState,
    command: DownCommand,
) -> Result<Vec<AppliedMigration<'_>>, PlanError> {
    let applied = applied_migrations(ledger).rev();
    match command {
        DownCommand::Count(count) => {
            // The numbers count the chosen migrations as `u64`, so no conversion from `usize` is
            // needed.
            let chosen: Vec<_> = (1..=count.get()).zip(applied).collect();
            let found = chosen.last().map_or(0, |&(number, _)| number);
            if found < count.get() {
                return Err(PlanError::DownCountTooLarge {
                    count: count.get(),
                    applied: found,
                });
            }
            Ok(chosen.into_iter().map(|(_, migration)| migration).collect())
        }
        DownCommand::To(last_kept) => {
            if last_kept != 0
                && !applied
                    .clone()
                    .any(|migration| migration.version.get() == last_kept)
            {
                return Err(PlanError::VersionNotApplied { version: last_kept });
            }
            Ok(applied
                .filter(|migration| migration.version.get() > last_kept)
                .collect())
        }
    }
}

/// What the down does to one migration, from its stored down. An irreversible migration has none,
/// so it refuses the down.
fn reverted_migration(migration: &AppliedMigration<'_>) -> Result<PlannedMigration, PlanError> {
    let stored_down = migration.row.down();
    if stored_down.is_empty() {
        return Err(PlanError::IrreversibleMigration {
            version: migration.version.get(),
        });
    }
    Ok(PlannedMigration {
        version: migration.version,
        name: migration.state.name().to_string(),
        statements: statements_to_send(
            stored_down.iter().map(String::as_str),
            Section::Down,
            migration.state.attempt(),
        ),
        closing_row: ClosingRow::Reverted,
    })
}
