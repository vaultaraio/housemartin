//! An `unlock`: one row `unlocked` that records that a person cleared a lock, and what it said.

use housemartin_core::RowKind;

use super::Runner;
use super::error::{RunError, request_failed};
use super::ledger::{LedgerWriter, NewRow};

/// The steps of an unlock that only the run that holds the lock may take.
pub(super) async fn record(runner: &Runner, cleared: String) -> Result<(), RunError> {
    // The state is not used, but the ledger is checked, so no row is added to a broken ledger.
    let (mut writer, _) = LedgerWriter::open(runner).await?;
    let row = NewRow {
        message: cleared,
        ..writer.row(RowKind::Unlocked, 0, "")
    };
    writer
        .write(row)
        .await
        .map_err(request_failed("write the row of the unlock"))?;
    Ok(())
}
