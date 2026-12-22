//! One run of an `up` or of a `down`: its steps in order, from the check that the server answers
//! to the release of the lock.

mod error;
mod ledger;
mod lock;
mod parse_check;
mod statement;

use clickhouse::Client;
use housemartin_core::{DownCommand, LedgerState, Plan, PlanError, Section, Source, UpCommand};

use ledger::LedgerWriter;

pub use error::{LockHolder, RequestError, RunError};

/// Carries out an `up` or a `down` on one target.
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

/// What a run was asked to do.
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

    /// The first failure is the result of the run. The lock is released after a failure too.
    async fn run(&self, command: Command) -> Result<Plan, RunError> {
        let target = Target {
            client: &self.client,
            database: self.source.settings().ledger_database(),
        };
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
        let outcome = self.run_locked(target, command).await;
        let released = lock::release(target).await;
        outcome.and_then(|plan| released.map(|()| plan))
    }

    /// The steps that only the run that holds the lock may take.
    async fn run_locked(&self, target: Target<'_>, command: Command) -> Result<Plan, RunError> {
        ledger::create_table(target).await?;
        let rows = ledger::read(target).await?;
        let last = rows
            .iter()
            .map(|row| row.sequence_number)
            .max()
            .unwrap_or(0);
        let state = LedgerState::read(rows)?;
        let plan = command.plan(&self.source, &state)?;
        parse_check::check(target.client, &plan, command.section()).await?;
        let mut writer = LedgerWriter {
            target,
            format: self.source.settings().format() as u16,
            build: &self.build,
            label: &self.label,
            last,
        };
        statement::carry_out(&mut writer, &plan, command.section()).await?;
        Ok(plan)
    }
}
