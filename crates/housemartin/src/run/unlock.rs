//! An unlock keeps the guard until it records the cleared lock and releases its own lock.

use housemartin_core::RowKind;

use super::error::{LockHolder, RunError};
use super::ledger::{LedgerWriter, NewRow, row_not_written};
use super::{LockedRun, RequestError, Target, lock};

pub(super) async fn clear(target: &Target<'_>, holder: &LockHolder) -> Result<(), RunError> {
    let (guard, own, cleared) = lock::take_over(target, holder).await?;
    let run = LockedRun {
        target,
        holder: &own,
    };
    let outcome = record(run, cleared).await;
    // Without a complete answer, the insert may still be running. Keep both
    // tables so that no other run can reuse its sequence number.
    let released = match &outcome {
        Err(RunError::RequestFailed {
            error: RequestError { error_code: 0, .. },
            ..
        }) => Ok(()),
        _ => guard.release(own).await,
    };
    outcome.map_err(|error| RunError::UnlockNotRecorded {
        database: target.ledger_database.to_string(),
        holder: Box::new(holder.clone()),
        error: Box::new(error),
    })?;
    released
}

async fn record(run: LockedRun<'_>, cleared: String) -> Result<(), RunError> {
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
