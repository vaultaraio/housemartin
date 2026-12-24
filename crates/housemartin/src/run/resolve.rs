//! A `resolve`: one row `resolved` that records a person's word on a statement.

use housemartin_core::{RowKind, StatementToResolve};

use super::LockedRun;
use super::error::RunError;
use super::ledger::{LedgerWriter, NewRow, row_not_written};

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
    run: LockedRun<'_>,
    statement: StatementToResolve,
    resolution: Resolution,
) -> Result<(), RunError> {
    let (mut writer, state) = LedgerWriter::open(run).await?;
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
        .map_err(row_not_written("write the row of the resolve"))?;
    Ok(())
}
