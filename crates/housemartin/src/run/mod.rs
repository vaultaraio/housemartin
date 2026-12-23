//! One run of an `up`, of a `down` or of a `resolve`: its steps in order, from the check that the
//! server answers to the release of the lock.

mod error;
mod ledger;
mod lock;
mod parse_check;
mod resolve;
mod statement;

use clickhouse::Client;
use housemartin_core::{
    DownCommand, LedgerState, Plan, PlanError, Section, Source, StatementToResolve, UpCommand,
};

use ledger::LedgerWriter;

pub use error::{LockHolder, RequestError, RunError};
pub use resolve::Resolution;

/// Carries out an `up` or a `down` on one target, and records a person's `resolve`.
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

    async fn run(&self, command: Command) -> Result<Plan, RunError> {
        self.under_lock(self.run_locked(command)).await
    }

    fn target(&self) -> Target<'_> {
        Target {
            client: &self.client,
            database: self.source.settings().ledger_database(),
        }
    }

    /// The steps around the work of every command that writes to the ledger: the check that the
    /// server answers, the ledger's database, the lock, and the release of the lock, also after a
    /// failure. The first failure is the result.
    async fn under_lock<T>(
        &self,
        work: impl Future<Output = Result<T, RunError>>,
    ) -> Result<T, RunError> {
        let target = self.target();
        target
            .client
            .query("SELECT 1")
            .execute()
            .await
            .map_err(|error| RunError::ServerNotAnswering {
                error: error.into(),
            })?;
        ledger::create_database(target).await?;
        lock::take(target, &self.build, &self.label).await?;
        // A future does nothing until it is awaited, so the work starts only under the lock.
        let outcome = work.await;
        let released = lock::release(target).await;
        outcome.and_then(|value| released.map(|()| value))
    }

    /// The steps of an up or a down that only the run that holds the lock may take.
    async fn run_locked(&self, command: Command) -> Result<Plan, RunError> {
        let target = self.target();
        ledger::create_table(target).await?;
        let rows = ledger::read(target).await?;
        let mut writer = LedgerWriter::after(&rows, self);
        let state = LedgerState::read(rows)?;
        let plan = command.plan(&self.source, &state)?;
        parse_check::check(target.client, &plan, command.section()).await?;
        statement::carry_out(&mut writer, &plan, command.section()).await?;
        Ok(plan)
    }
}
