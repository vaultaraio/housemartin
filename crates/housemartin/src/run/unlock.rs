//! An `unlock`: one row `unlocked` that records that a person cleared a lock, and what it said.

use housemartin_core::RowKind;

use super::LockedRun;
use super::error::RunError;
use super::ledger::{LedgerWriter, NewRow, row_not_written};

/// The steps of an unlock that only the run that holds the lock may take.
pub(super) async fn record(run: LockedRun<'_>, cleared: String) -> Result<(), RunError> {
    // The state is not used, but the ledger is checked, so no row is added to a broken ledger.
    let (mut writer, _) = LedgerWriter::open(run).await?;
    let row = NewRow {
        message: cleared,
        ..writer.row(RowKind::Unlocked, 0, "")
    };
    writer
        .write(row)
        .await
        .map_err(row_not_written("write the row of the unlock"))?;
    Ok(())
}
