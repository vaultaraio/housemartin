//! What an up and a down both read from the attempts of a ledger: whether a statement waits for a
//! person, and which statements of a section are still to send.

use alloc::string::ToString;
use alloc::vec::Vec;

use super::{PlanError, PlannedStatement};
use crate::ledger::{AttemptStatement, LedgerState, StatementState};
use crate::migration::Section;

/// Refuses a ledger in which a statement of any migration waits for a person. When there are
/// several, the error names the one in the lowest version, then in the up before the down, then at
/// the lowest position.
pub(super) fn check_nothing_waits(ledger: &LedgerState) -> Result<(), PlanError> {
    for (version, migration) in ledger.migrations() {
        let waiting = migration
            .attempt()
            .iter()
            .find(|statement| statement.state() == StatementState::WaitingForAPerson);
        if let Some(statement) = waiting {
            return Err(PlanError::StatementWaitingForAPerson {
                version: version.get(),
                section: statement.section(),
                position: statement.position(),
            });
        }
    }
    Ok(())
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
