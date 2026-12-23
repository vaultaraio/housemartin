//! What is read from the attempts of a ledger: which statements wait for a person, and which
//! statements of a section are still to send.

use alloc::string::ToString;
use alloc::vec::Vec;

use super::{PlanError, PlannedStatement};
use crate::ledger::{AttemptStatement, LedgerState, MigrationState, StatementState};
use crate::migration::{Section, Version};

/// Refuses a ledger in which a statement of any migration waits for a person. When there are
/// several, the error names the one in the lowest version, then in the up before the down, then at
/// the lowest position.
pub(super) fn check_nothing_waits(ledger: &LedgerState) -> Result<(), PlanError> {
    let first = ledger
        .migrations()
        .iter()
        .flat_map(|(version, migration)| waiting_statements(*version, migration))
        .next();
    match first {
        Some(reason) => Err(reason),
        None => Ok(()),
    }
}

/// The statements of one migration that wait for a person, each as the error that it gives, in the
/// order of the attempt: the up before the down, then by position.
pub(super) fn waiting_statements(
    version: Version,
    migration: &MigrationState,
) -> impl Iterator<Item = PlanError> {
    migration
        .attempt()
        .iter()
        .filter(|statement| statement.state() == StatementState::WaitingForAPerson)
        .map(move |statement| PlanError::StatementWaitingForAPerson {
            version: version.get(),
            section: statement.section(),
            position: statement.position(),
        })
}

/// The attempt of a migration, which is empty for one that the ledger does not hold.
pub(super) fn attempt_of(ledger: &LedgerState, version: Version) -> &[AttemptStatement] {
    ledger
        .migrations()
        .get(&version)
        .map_or_else(Default::default, MigrationState::attempt)
}

/// The statements of one section that are still to send. `texts` must hold every statement of the
/// section in order, because the position of each one is counted from them. A statement that is
/// done in the attempt is left out.
pub(super) fn statements_to_send<'a>(
    texts: impl IntoIterator<Item = &'a str>,
    section: Section,
    attempt: &[AttemptStatement],
) -> Vec<PlannedStatement> {
    let is_done = |position| {
        attempt.iter().any(|statement| {
            statement.section() == section
                && statement.position() == position
                && statement.state() == StatementState::Done
        })
    };
    texts
        .into_iter()
        .zip(1_u32..)
        .filter(|&(_, position)| !is_done(position))
        .map(|(text, position)| PlannedStatement {
            position,
            text: text.to_string(),
        })
        .collect()
}
