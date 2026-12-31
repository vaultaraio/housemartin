//! A `status`: a look at a target that changes nothing, so that a person can see what is applied,
//! what is pending, what waits for them and who holds the lock before they act.

use housemartin_core::{LedgerState, Listing, Plan, PlanError, UpCommand};

use super::error::{LockHolder, RunError};
use super::{LedgerRevision, Runner, lock};

/// What a target looked like when [`Runner::status`] read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    ledger_database: String,
    lock_holder: Option<LockHolder>,
    lock_guarded: bool,
    ledger: LedgerState,
    revision: Option<LedgerRevision>,
    up_plan: Result<Plan, PlanError>,
    listing: Listing,
}

impl Status {
    /// The name of the ledger's database in use: the one that was given to the runner, or else
    /// the one that the source's settings name.
    #[must_use]
    pub fn ledger_database(&self) -> &str {
        &self.ledger_database
    }

    /// Who holds the lock, or `None` when no lock was seen.
    #[must_use]
    pub fn lock_holder(&self) -> Option<&LockHolder> {
        self.lock_holder.as_ref()
    }

    /// Returns `true` if the runner saw a lock guard. An interrupted release or takeover
    /// can leave the guard behind even when the lock is gone.
    #[must_use]
    pub fn is_guarded(&self) -> bool {
        self.lock_guarded
    }

    /// Pass this revision to [`Runner::resolve`] after reviewing this status and the target.
    /// [`RunError::StatementFailed`] holds the same value for the ledger as that run left it.
    /// A missing ledger or an unverifiable table identity gives `None`.
    #[must_use]
    pub fn revision(&self) -> Option<LedgerRevision> {
        self.revision.clone()
    }

    /// What the ledger says about each migration that has a row, as the core reads it.
    #[must_use]
    pub fn ledger(&self) -> &LedgerState {
        &self.ledger
    }

    /// What an `up` of every pending migration would do: its plan.
    ///
    /// # Errors
    ///
    /// The reason that the plan is refused. It is part of the status, and not an error of
    /// [`Runner::status`].
    pub fn up_plan(&self) -> Result<&Plan, &PlanError> {
        self.up_plan.as_ref()
    }

    /// Every migration of the source and of the ledger with its state, and with each reason that
    /// an `up` of every pending migration is refused because of it. It is there also when the plan
    /// is refused.
    #[must_use]
    pub fn listing(&self) -> &Listing {
        &self.listing
    }
}

impl Runner {
    /// Looks at the target and returns what it holds:
    ///
    /// - the name of the ledger's database in use,
    /// - the holder of the lock, if there is a lock, and whether the guard is held,
    /// - the ledger revision when its table can be identified,
    /// - the state of the ledger: what is applied, what stopped partway and which statement waits
    ///   for a person,
    /// - what an `up` of every pending migration would do now: its plan, or the reason that the
    ///   plan is refused. That reason is part of the status. It is not an error of `status`,
    /// - the listing: every migration with its state (applied, partly reverted, partly applied or
    ///   pending) and each reason that such an `up` is refused because of it.
    ///
    /// The plan compares the source with the ledger only. An `up` is still refused with `locked`
    /// while the lock is held, and it still has the server parse every statement before it sends
    /// one. When the plan is refused, the status holds the first problem of the plan and no plan.
    /// The listing still holds every migration and every reason.
    ///
    /// **It changes nothing.** It only reads: it creates no database and no table, takes no lock
    /// and writes no row, and a lock that is held does not refuse it. A target with no ledger
    /// reads as an empty ledger: nothing applied, every migration of the source pending.
    ///
    /// **The target can change during a status check.** The runner reads the lock, guard and
    /// ledger separately, in that order. A statement can appear to be waiting for a person
    /// while it is still running.
    ///
    /// - When the status shows a holder of the lock and a statement that waits, the run of the
    ///   lock may be alive and the statement may be running now. Do not resolve it and do not
    ///   unlock. Wait and look again, or verify that the run and all its requests have stopped.
    /// - When the status shows no holder, a run may still be alive. A run can take the lock after
    ///   the lock was read, and its `started` row can then be in the ledger that is read next. So
    ///   look again before a `resolve`.
    ///
    /// [`Runner::resolve`] requires the [`Status::revision`] that was reviewed. It takes the
    /// lock and checks that the ledger is still the same table with the same last sequence
    /// number. A person still needs to check the target and verify that the run and all
    /// its requests have stopped.
    ///
    /// Check [`Status::is_guarded`] even when no lock is visible.
    /// [`Runner::unlock`] checks all five values under the guard. An empty lock ID or
    /// a guard that remains after an interruption calls for the lock recovery steps in the README.
    ///
    /// # What it needs, and its limit
    ///
    /// The database user needs `SELECT` on `ledger`, `lock` and `lock_guard` in the ledger database
    /// when present, or `SELECT` on that database. A ledger that the user may not read is an error,
    /// `request-failed` with the server's text, which names the missing grant. It is never an
    /// empty ledger. A lock that the user may not see is the same error, and never "no lock"
    /// (checked on ClickHouse 27.1.1.785 on 23 December 2026).
    ///
    /// The limit that remains: a status trusts the server's answer that there is no such table. A
    /// server that gave that answer for a table that its user may not read would make a status say
    /// that there is no lock, or that nothing is applied. ClickHouse 27.1.1.785 answers with code
    /// 497 there (checked on 23 December 2026).
    ///
    /// # Example
    ///
    /// ```no_run
    /// # use housemartin::Runner;
    /// # async fn example(runner: Runner) -> Result<(), Box<dyn std::error::Error>> {
    /// let status = runner.status().await?;
    ///
    /// println!("ledger database: {}", status.ledger_database());
    /// if status.is_guarded() {
    ///     println!("A lock release or takeover may be in progress.");
    /// }
    /// if let Some(holder) = status.lock_holder() {
    ///     println!(
    ///         "locked by user {} since {} UTC, build {}, label {}, lock ID {}",
    ///         holder.user, holder.since, holder.build, holder.label, holder.id
    ///     );
    /// }
    /// for migration in status.listing().migrations() {
    ///     println!(
    ///         "{} {} {}",
    ///         migration.version().get(),
    ///         migration.name(),
    ///         migration.state().name()
    ///     );
    ///     for reason in migration.reasons() {
    ///         println!("  an up would be refused: {reason}");
    ///     }
    /// }
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`RunError::ServerNotAnswering`] when the server does not answer,
    /// [`RunError::RequestFailed`] when a required read fails, and [`RunError::Ledger`] for a ledger that
    /// the core refuses. A ledger from another database gives [`RunError::DatabaseDiffers`] and
    /// one without a recognized binding gives [`RunError::LedgerNotBound`].
    /// If only the table identity lookup fails, [`Status::revision`] returns `None`.
    /// A plan error stays in [`Status::up_plan`].
    pub async fn status(&self) -> Result<Status, RunError> {
        let target = self.target().await?;
        let lock_holder = lock::holder(&target).await?;
        let lock_guarded = lock::is_guarded(&target).await?;
        let (ledger, revision) = LedgerRevision::read(&target).await?;
        let up_plan = Plan::up(&self.source, &ledger, UpCommand::All);
        let listing = Listing::of(&self.source, &ledger);
        Ok(Status {
            ledger_database: target.ledger_database.to_string(),
            lock_holder,
            lock_guarded,
            ledger,
            revision,
            up_plan,
            listing,
        })
    }
}
