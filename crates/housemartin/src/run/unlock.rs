//! An unlock keeps the guard until it records the cleared lock and releases its own lock.

use housemartin_core::RowKind;

use super::error::{LockHolder, RunError};
use super::ledger::{LedgerWriter, NewRow, row_not_written};
use super::{LockedRun, RequestError, Runner, Target, ledger, lock};

impl Runner {
    /// Clears the lock that a dead run left, and writes one row `unlocked` to the ledger. The row
    /// holds what the cleared lock said, with the build and the label of this runner and the
    /// database user.
    ///
    /// Pass the whole holder from [`Runner::status`] or [`RunError::Locked`], including its
    /// opaque ID. Two acquisitions can share the same time, user, build and label.
    ///
    /// **Verify first that the run and every outstanding request have stopped.** Never call
    /// this automatically. A live writer whose lock is cleared stops with
    /// [`RunError::LockLost`] at its next row, or this unlock ends with
    /// [`RunError::UnlockNotRecorded`] when the writer's row came first. A statement that the
    /// writer had sent goes on.
    ///
    /// On one server the runner takes an exclusive guard, reads the named lock again, checks
    /// ledger access, then holds the guard through takeover, recording and release. The source
    /// supplies only the settings. A different holder survives a delayed request.
    ///
    /// Known limit: a crash, cancellation or lost reply may leave the guard, either lock or
    /// an unconfirmed row. Stop writers, inspect the target and follow the lock recovery
    /// steps in the README. Never repeat an unconfirmed change automatically.
    ///
    /// ```no_run
    /// use housemartin::{LockHolder, RunError, Runner};
    ///
    /// // The operator supplies the holder after verifying that the run and its requests have ended.
    /// async fn clear_verified_lock(runner: &Runner, holder: &LockHolder) -> Result<(), RunError> {
    ///     runner.unlock(holder).await
    /// }
    /// ```
    ///
    /// # Errors
    ///
    /// [`RunError::NotLocked`] for no visible lock, [`RunError::LockDiffers`] for a different
    /// holder, [`RunError::LockNotIdentified`] for an older or unreadable lock and
    /// [`RunError::LockGuarded`] for an existing guard. A failed request gives
    /// [`RunError::RequestFailed`]. After takeover, [`RunError::UnlockNotRecorded`] means
    /// the row may be missing. [`RunError::LockNotReleased`] means the row was written but
    /// release was unconfirmed. Losing the lock before release gives [`RunError::LockLost`].
    pub async fn unlock(&self, holder: &LockHolder) -> Result<(), RunError> {
        let target = self.target().await?;
        ledger::check_before_lock(&target).await?;
        clear(&target, holder).await
    }
}

async fn clear(target: &Target<'_>, holder: &LockHolder) -> Result<(), RunError> {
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
