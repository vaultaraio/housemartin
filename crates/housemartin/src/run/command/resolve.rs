//! A `resolve`: one row `resolved` that records a person's word on a statement.

use housemartin_core::{RowKind, StatementToResolve};

use crate::run::error::RunError;
use crate::run::ledger_writer::{LedgerWriter, NewRow, row_not_written};
use crate::run::revision::LedgerRevision;
use crate::run::{LockedRun, Runner, ledger, lock};

/// What a person says about a statement, after checking on the target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Resolution {
    /// The statement ran. The next `up` or `down` leaves it out and goes on after it.
    Ran,
    /// The statement did not run. The next `up` or `down` sends it again.
    NotRun,
}

impl Runner {
    /// Records what a person found on the target about a statement: that it ran, or that it did
    /// not. It is the way out when a statement waits for a person. `statement` holds the version,
    /// the section and the position that the error which named the statement gives. After
    /// [`Resolution::Ran`] the next `up` or `down` leaves the statement out, and after
    /// [`Resolution::NotRun`] it sends it again.
    ///
    /// A statement that waits is not the only one that can be resolved. So can a finished
    /// statement of a migration that stopped partway, when a person undid it by hand and resolves
    /// it as not run. A resolution can also record work already done on a stored down, even
    /// before a `down` has sent it. A failed parse check alone calls for no resolution.
    ///
    /// This only records the resolution. Check the target first and make sure that no run or
    /// query for the statement is still active.
    /// Keep the revision from [`Status::revision`](super::Status::revision), or from
    /// [`RunError::StatementFailed`], with the statement that was reviewed.
    /// If the ledger changes or the runner cannot verify the revision, review status and
    /// the target again before deciding what happened. Never refresh a revision automatically.
    /// The source is used for its settings only.
    ///
    /// The run reads its lock before it writes the row and before it releases the lock. When the
    /// lock is no longer its own, because it was cleared or replaced while the run was alive, the
    /// run stops and ends with [`RunError::LockLost`].
    ///
    /// Dropping the future, as a timeout or a `select` can, may leave the lock in place.
    /// The row may already have been written. Check [`Runner::status`] before proceeding.
    ///
    /// ```no_run
    /// use housemartin::{LedgerRevision, Resolution, RunError, Runner, StatementToResolve};
    ///
    /// // The operator reviews one status, checks the target and submits all three together.
    /// async fn record_review(
    ///     runner: &Runner,
    ///     statement: StatementToResolve,
    ///     resolution: Resolution,
    ///     reviewed: LedgerRevision,
    /// ) -> Result<(), RunError> {
    ///     runner.resolve(statement, resolution, reviewed).await
    /// }
    /// ```
    ///
    /// # Errors
    ///
    /// [`RunError::LedgerChanged`] means the table identity or last sequence number changed,
    /// or the runner could not verify the identity. [`RunError::Resolve`] means the reviewed
    /// statement cannot be resolved. [`RunError::kind`] names the first error that stopped the run.
    pub async fn resolve(
        &self,
        statement: StatementToResolve,
        resolution: Resolution,
        revision: LedgerRevision,
    ) -> Result<(), RunError> {
        let target = self.run_target().await?;
        ledger::check_before_lock(&target).await?;
        revision.check_identity(&target).await?;
        if target.cluster.is_some() {
            ledger::create_database(&target).await?;
        }
        let holder = lock::take(&target).await?;
        target
            .then_release(holder, async |run| {
                revision.record(run, statement, resolution).await
            })
            .await
    }
}

impl LedgerRevision {
    async fn record(
        self,
        run: LockedRun<'_>,
        statement: StatementToResolve,
        resolution: Resolution,
    ) -> Result<(), RunError> {
        let (state, current) = Self::read(run.target).await?;
        if current.as_ref() != Some(&self) {
            return Err(RunError::LedgerChanged);
        }
        let mut writer = LedgerWriter::new(run, self.last);
        let migration = statement.migration_in(&state)?;
        let row = NewRow {
            section: statement.section.name().to_string(),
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
}
