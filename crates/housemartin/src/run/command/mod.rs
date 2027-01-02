//! The commands of the runner. `up`, `down`, adopt and rebuild are here, with what every run of
//! them does under the lock. The other commands are in the files of this folder.

mod dry_run;
mod history;
mod mark;
mod resolve;
mod status;
mod unlock;

use housemartin_core::{DownCommand, LedgerState, Plan, PlanError, Section, Source, UpCommand};

use super::error::RunError;
use super::ledger_writer::LedgerWriter;
use super::{LockedRun, Runner, ledger, lock, parse_check, statement};

pub use dry_run::PreparedDown;
pub use history::{History, HistoryRow};
pub use mark::Mark;
pub use resolve::Resolution;
pub use status::Status;

/// What an up, a down or an adopt, or a dry run of one, was asked to do.
#[derive(Clone, Copy)]
enum Command {
    Up(UpCommand),
    Down(DownCommand),
    Adopt(u64),
}

impl Command {
    /// The section whose statements the command sends.
    fn section(self) -> Section {
        match self {
            Self::Up(_) | Self::Adopt(_) => Section::Up, // An adopt sends no statement.
            Self::Down(_) => Section::Down,
        }
    }

    fn plan(self, source: &Source, ledger: &LedgerState) -> Result<Plan, PlanError> {
        match self {
            Self::Up(command) => Plan::up(source, ledger, command),
            Self::Down(command) => Plan::down(ledger, command),
            Self::Adopt(version) => Plan::adopt(source, ledger, version),
        }
    }
}

impl Runner {
    /// Applies the pending migrations of the source and returns the plan that it carried out.
    /// The first run on a target creates the ledger, so there is no step before it.
    ///
    /// The run reads its lock before each row that it writes and before it releases the lock. When
    /// the lock is no longer its own, because it was cleared or replaced while the run was alive,
    /// the run stops and ends with [`RunError::LockLost`].
    ///
    /// Dropping the future, as a timeout or a `select` can, may leave a lock or a
    /// statement marked as started. Check [`Runner::status`] and inspect the target before proceeding.
    ///
    /// # Errors
    ///
    /// The first thing that ended the run. [`RunError::kind`] names it, and its message says what
    /// to do next.
    pub async fn up(&self, command: UpCommand) -> Result<Plan, RunError> {
        self.run(Command::Up(command), None).await
    }

    /// Reverts applied migrations with the down that the ledger holds, and returns the plan that
    /// it carried out. The source is used for its settings only. For a down that needs
    /// confirmation, use [`Runner::prepare_down`] instead.
    ///
    /// The run checks its lock before each write and before releasing it. If the lock was
    /// cleared or replaced, the run stops with [`RunError::LockLost`] as the cause.
    ///
    /// Dropping the future, as a timeout or a `select` can, may leave a lock or a
    /// statement marked as started. Check [`Runner::status`] and inspect the target before proceeding.
    ///
    /// # Errors
    ///
    /// Once the runner accepts the plan under the lock, a failure gives [`RunError::DownInterrupted`].
    /// Match its `error` for the original cause and use [`RunError::kind`] for that cause's kind.
    ///
    /// Check [`Runner::status`] and inspect the target and lock. If all planned reversions were
    /// confirmed, the down is complete. If work remains, review a fresh plan with
    /// `DownCommand::To(version_to_keep)` because repeating a count can revert more migrations.
    pub async fn down(&self, command: DownCommand) -> Result<Plan, RunError> {
        self.run(Command::Down(command), None).await
    }

    /// Records the pending migrations up to `version` as applied, under the lock, and runs none.
    /// It does not check what the target holds. [`Runner::up`] says more about a run.
    ///
    /// # Errors
    ///
    /// The first thing that ended the run. A migration that is partly applied is not adopted.
    pub async fn adopt(&self, version: u64) -> Result<Plan, RunError> {
        self.run(Command::Adopt(version), None).await
    }

    /// Reverts every applied migration, then applies every migration of the source, under one
    /// lock and after the server parsed both plans. Returns the plan of the down, then of the up.
    /// An irreversible migration does not refuse it, and nothing is sent to revert it.
    ///
    /// # Errors
    ///
    /// `target-protected` on a protected target, or else the first thing that ended the run.
    pub async fn rebuild(&self) -> Result<(Plan, Plan), RunError> {
        self.under_lock(None, async |run| {
            let (mut writer, state) = LedgerWriter::open(run).await?;
            let (down, up) = Plan::rebuild(&self.source, &state)?;
            parse_check::check(&run.target.client, &down, Section::Down).await?;
            parse_check::check(&run.target.client, &up, Section::Up).await?;
            for migration in down.migrations() {
                statement::carry_out(&mut writer, migration, Section::Down).await?;
            }
            for migration in up.migrations() {
                statement::carry_out(&mut writer, migration, Section::Up).await?;
            }
            Ok((down, up))
        })
        .await
    }

    async fn under_lock<T>(
        &self,
        prepared: Option<&PreparedDown<'_>>,
        work: impl AsyncFnOnce(LockedRun<'_>) -> Result<T, RunError>,
    ) -> Result<T, RunError> {
        let target = self.run_target().await?;
        if let Some(prepared) = prepared {
            // A stale confirmation must give `down-changed` before a binding error can mask it.
            prepared.check_target(&target).await?;
        }
        ledger::check_before_lock(&target).await?;
        ledger::create_database(&target).await?;
        let holder = lock::take(&target).await?;
        target.then_release(holder, work).await
    }

    async fn run(
        &self,
        command: Command,
        prepared: Option<&PreparedDown<'_>>,
    ) -> Result<Plan, RunError> {
        let mut down = None;
        let mut reverted = Vec::new();
        self.under_lock(prepared, async |run| {
            let (mut writer, state) = LedgerWriter::open(run).await?;
            let plan = command.plan(&self.source, &state);
            if let Some(prepared) = prepared {
                prepared.check(&writer, plan.as_ref().ok()).await?;
            }
            let plan = plan?;
            if let Command::Down(_) = command {
                let planned = plan.migrations().len();
                let mut applied = state
                    .migrations()
                    .iter()
                    .rev()
                    .filter(|(_, migration)| migration.applied().is_some());
                let version_to_keep = applied.nth(planned).map_or(0, |(version, _)| version.get());
                down = Some((version_to_keep, planned));
            }
            parse_check::check(&run.target.client, &plan, command.section()).await?;
            for migration in plan.migrations() {
                statement::carry_out(&mut writer, migration, command.section()).await?;
                if down.is_some() {
                    reverted.push(migration.version().get());
                }
            }
            Ok(plan)
        })
        .await
        .map_err(|error| match down {
            Some((version_to_keep, planned)) => RunError::DownInterrupted {
                version_to_keep,
                reverted,
                planned,
                error: Box::new(error),
            },
            None => error,
        })
    }
}
