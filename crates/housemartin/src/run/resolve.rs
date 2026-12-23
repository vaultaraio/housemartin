//! A `resolve`: one row `resolved` that records a person's word on a statement.

use housemartin_core::{LedgerState, RowKind, StatementToResolve};

use super::Runner;
use super::error::{RunError, request_failed};
use super::ledger::{self, LedgerWriter, NewRow};

/// What a person says about a statement, after checking on the target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Resolution {
    /// The statement ran. The next `up` or `down` leaves it out and goes on after it.
    Ran,
    /// The statement did not run. The next `up` or `down` sends it again.
    NotRun,
}

/// The steps of a resolve that only the run that holds the lock may take.
pub(super) async fn record(
    runner: &Runner,
    statement: StatementToResolve,
    resolution: Resolution,
) -> Result<(), RunError> {
    let target = runner.target();
    ledger::create_table(target).await?;
    let rows = ledger::read(target).await?;
    let mut writer = LedgerWriter::after(&rows, runner);
    let state = LedgerState::read(rows)?;
    let migration = statement.migration_in(&state)?;
    let row = NewRow {
        section: statement.section.name(),
        position: statement.position,
        ran: resolution == Resolution::Ran,
        ..writer.row(RowKind::Resolved, statement.version, migration.name())
    };
    writer
        .write(row)
        .await
        .map_err(request_failed("write the row of the resolve"))?;
    Ok(())
}
