//! One run of an `up`, of a `down`, of a `resolve` or of an `unlock`: its steps in order, from the
//! check that the server answers to the release of the lock.

#![expect(
    clippy::result_large_err,
    reason = "a run's error holds what a person needs to act on it, such as the values of a lock, and each function that returns one waits for a server, so moving a large result costs nothing that matters"
)]

mod error;
mod ledger;
mod lock;
mod parse_check;
mod resolve;
mod statement;
mod unlock;

use clickhouse::Client;
use housemartin_core::{
    DownCommand, LedgerState, Plan, PlanError, Section, Source, StatementToResolve, UpCommand,
};

use ledger::LedgerWriter;

pub use error::{LockHolder, RequestError, RunError};
pub use resolve::Resolution;

/// Carries out an `up` or a `down` on one target, records a person's `resolve` and clears a stale
/// lock with `unlock`.
#[derive(Debug, Clone)]
pub struct Runner {
    client: Client,
    source: Source,
    build: String,
    label: String,
}

/// The server of a run and the database that holds its ledger.
#[derive(Clone, Copy)]
struct Target<'a> {
    client: &'a Client,
    database: &'a str,
}

/// What a run of an up or of a down was asked to do.
#[derive(Clone, Copy)]
enum Command {
    Up(UpCommand),
    Down(DownCommand),
}

impl Command {
    /// The section whose statements the command sends.
    fn section(self) -> Section {
        match self {
            Self::Up(_) => Section::Up,
            Self::Down(_) => Section::Down,
        }
    }

    fn plan(self, source: &Source, ledger: &LedgerState) -> Result<Plan, PlanError> {
        match self {
            Self::Up(command) => Plan::up(source, ledger, command),
            Self::Down(command) => Plan::down(ledger, command),
        }
    }
}

impl Runner {
    /// Makes a runner that works through `client`, which keeps its address, credentials and
    /// database. The source also names the database of the ledger.
    ///
    /// `build` is the text that names the calling program on every row of the ledger. The macro
    /// [`runner!`](crate::runner) fills it in from the calling package.
    #[must_use]
    pub fn new(client: Client, source: Source, build: impl Into<String>) -> Self {
        Self {
            client,
            source,
            build: build.into(),
            label: String::new(),
        }
    }

    /// Sets the label that every row of a run holds, and the lock too. It is empty unless set,
    /// and it is stored as given.
    #[must_use]
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// Applies the pending migrations of the source and returns the plan that it carried out.
    /// The first run on a target creates the ledger, so there is no step before it.
    ///
    /// Dropping the future, as a timeout or a `select` can, ends the run as a crash does: the
    /// lock stays, a statement may be left as started, and the next run says how to clear the
    /// lock.
    ///
    /// # Errors
    ///
    /// The first thing that ended the run. [`RunError::kind`] names it, and its message says what
    /// to do next.
    pub async fn up(&self, command: UpCommand) -> Result<Plan, RunError> {
        self.run(Command::Up(command)).await
    }

    /// Reverts applied migrations with the down that the ledger holds, and returns the plan that
    /// it carried out. The source is used for its settings only.
    ///
    /// Dropping the future, as a timeout or a `select` can, ends the run as a crash does: the
    /// lock stays, a statement may be left as started, and the next run says how to clear the
    /// lock.
    ///
    /// # Errors
    ///
    /// The first thing that ended the run. [`RunError::kind`] names it, and its message says what
    /// to do next.
    pub async fn down(&self, command: DownCommand) -> Result<Plan, RunError> {
        self.run(Command::Down(command)).await
    }

    /// Records what a person found on the target about a statement: that it ran, or that it did
    /// not. It is the way out when a statement waits for a person. `statement` holds the version,
    /// the section and the position that the error which named the statement gives. After
    /// [`Resolution::Ran`] the next `up` or `down` leaves the statement out, and after
    /// [`Resolution::NotRun`] it sends it again.
    ///
    /// A statement that waits is not the only one that can be resolved. So can a finished
    /// statement of a migration that stopped partway, when a person undid it by hand and resolves
    /// it as not run. So can a statement of the stored down of an applied migration, also before
    /// a `down` has sent it: when the server will not run it, a person reverts it by hand and
    /// resolves it as ran.
    ///
    /// It only records the resolution and sends no statement of a migration, so check the target
    /// first.
    /// The source is used for its settings only.
    ///
    /// Dropping the future, as a timeout or a `select` can, ends the run as a crash does: the
    /// lock stays, the row may or may not be written, and the next run says how to clear the
    /// lock.
    ///
    /// ```no_run
    /// use housemartin::{Resolution, RunError, Runner, StatementToResolve, UpCommand};
    ///
    /// # async fn example(runner: Runner) -> Result<(), Box<dyn std::error::Error>> {
    /// if let Err(RunError::StatementFailed {
    ///     version,
    ///     section,
    ///     position,
    ///     ..
    /// }) = runner.up(UpCommand::All).await
    /// {
    ///     // A person checks on the target whether the statement ran. Here it did not.
    ///     let statement = StatementToResolve {
    ///         version,
    ///         section,
    ///         position,
    ///     };
    ///     runner.resolve(statement, Resolution::NotRun).await?;
    /// }
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// The first thing that ended the run. It is [`RunError::Resolve`] when the statement cannot
    /// be resolved. [`RunError::kind`] names it, and its message says what to do next.
    pub async fn resolve(
        &self,
        statement: StatementToResolve,
        resolution: Resolution,
    ) -> Result<(), RunError> {
        self.under_lock(resolve::record(self, statement, resolution))
            .await
    }

    /// Clears the lock that a dead run left, and writes one row `unlocked` to the ledger. The row
    /// holds what the cleared lock said, with the build and the label of this runner and the
    /// database user.
    ///
    /// `holder` names the lock: the four values of the error [`RunError::Locked`],
    /// [`RunError::LockDiffers`] or [`RunError::LockNotReleased`]. The lock is cleared only when it
    /// says exactly these values.
    ///
    /// **Make sure first that no run is alive.** `unlock` cannot check it, so a program must never
    /// call it by itself after `locked`. When the run of the lock is alive after all, two runs can
    /// write to the ledger at once, both may write the same sequence number, and the next reader
    /// refuses the ledger with `duplicate-sequence-number`.
    ///
    /// Known limit: nothing holds the lock between the moment `unlock` reads it and the moment it
    /// takes it over. When the named lock is released in that time and a new run takes the lock,
    /// or two people clear the same lock at once, a live run loses its lock. And when the answer
    /// to the takeover is lost, the call can fail with `request-failed` although the named lock is
    /// gone: the next run then reports `locked` with the values of the unlock's own lock.
    ///
    /// The source is used for its settings only.
    ///
    /// Until the lock is taken over, a failure changes nothing. After that the named lock is gone.
    /// A failure is then [`RunError::UnlockNotRecorded`] when the row may be missing, and
    /// [`RunError::LockNotReleased`] when the row is written and only the release of the unlock's
    /// own lock failed.
    ///
    /// Dropping the future, as a timeout or a `select` can, ends the run as a crash does: a lock
    /// may stay, the named one or the one of this run, the row may or may not be written, and the
    /// next run says how to clear the lock.
    ///
    /// ```no_run
    /// use housemartin::{RunError, Runner, UpCommand};
    ///
    /// # async fn example(runner: Runner) -> Result<(), Box<dyn std::error::Error>> {
    /// if let Err(RunError::Locked { holder, .. }) = runner.up(UpCommand::All).await {
    ///     // A person makes sure that no run is alive. A program must not decide this.
    ///     runner.unlock(&holder).await?;
    /// }
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// The first thing that ended the run, and [`RunError::kind`] names it. It is
    /// [`RunError::NotLocked`] when `unlock` finds no lock, [`RunError::LockDiffers`] when the lock
    /// is not the one that was named, and [`RunError::UnlockNotRecorded`] when a step failed after
    /// the lock was taken over.
    pub async fn unlock(&self, holder: &LockHolder) -> Result<(), RunError> {
        self.server_answers().await?;
        let (own, cleared) = lock::take_over(self, holder).await?;
        let recorded = async {
            unlock::record(self, cleared)
                .await
                .map_err(|error| RunError::UnlockNotRecorded {
                    database: self.target().database.to_string(),
                    holder: holder.clone(),
                    error: Box::new(error),
                })
        };
        self.then_release(own, recorded).await
    }

    async fn run(&self, command: Command) -> Result<Plan, RunError> {
        self.under_lock(self.run_locked(command)).await
    }

    fn target(&self) -> Target<'_> {
        Target {
            client: &self.client,
            database: self.source.settings().ledger_database(),
        }
    }

    /// The steps around the work of an up, a down or a resolve: the check that the server answers,
    /// the ledger's database, the lock, and the release of the lock.
    async fn under_lock<T>(
        &self,
        work: impl Future<Output = Result<T, RunError>>,
    ) -> Result<T, RunError> {
        self.server_answers().await?;
        ledger::create_database(self.target()).await?;
        let holder = lock::take(self).await?;
        self.then_release(holder, work).await
    }

    /// Does the work of a run that holds the lock and releases the lock, also after a failure.
    /// The first failure is the result.
    async fn then_release<T>(
        &self,
        holder: LockHolder,
        work: impl Future<Output = Result<T, RunError>>,
    ) -> Result<T, RunError> {
        // A future does nothing until it is awaited, so the work starts only under the lock.
        let outcome = work.await;
        let released = lock::release(self.target(), holder).await;
        outcome.and_then(|value| released.map(|()| value))
    }

    /// The first step of every run.
    async fn server_answers(&self) -> Result<(), RunError> {
        self.client
            .query("SELECT 1")
            .execute()
            .await
            .map_err(|error| RunError::ServerNotAnswering {
                error: error.into(),
            })
    }

    /// The steps of an up or a down that only the run that holds the lock may take.
    async fn run_locked(&self, command: Command) -> Result<Plan, RunError> {
        let target = self.target();
        let (mut writer, state) = LedgerWriter::open(self).await?;
        let plan = command.plan(&self.source, &state)?;
        parse_check::check(target.client, &plan, command.section()).await?;
        statement::carry_out(&mut writer, &plan, command.section()).await?;
        Ok(plan)
    }
}
