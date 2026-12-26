//! What a runner does on a target. A run of an `up`, of a `down`, of a `resolve` or of an
//! `unlock` takes its steps from the check that the server answers to the release of the lock. A
//! `status` only reads, and so does a dry run of an `up` or of a `down`.

mod dry_run;
mod error;
mod ledger;
mod lock;
mod parse_check;
mod request_error;
mod resolve;
mod statement;
mod status;
mod unlock;

use clickhouse::Client;
use housemartin_core::{
    DownCommand, LedgerState, Plan, PlanError, Section, Settings, Source, StatementToResolve,
    UpCommand,
};

use ledger::LedgerWriter;

pub use dry_run::PreparedDown;
pub use error::{LockHolder, RunError, StatementWithNoOutcome};
pub use request_error::RequestError;
pub use resolve::Resolution;
pub use status::Status;

/// Carries out an `up` or a `down` on one target, records a person's `resolve`, clears a stale
/// lock with `unlock` and looks at the target with `status`. A dry run shows what an `up` or a
/// `down` would do.
#[derive(Debug, Clone)]
pub struct Runner {
    client: Client,
    source: Source,
    build: String,
    label: String,
    ledger_database: String,
}

/// The server that a command works on and the database that holds its ledger.
#[derive(Clone, Copy)]
struct Target<'a> {
    client: &'a Client,
    database: &'a str,
}

/// A runner and what the lock of its run says. Every row is written under that lock.
#[derive(Clone, Copy)]
struct LockedRun<'a> {
    runner: &'a Runner,
    holder: &'a LockHolder,
}

/// What an up or a down, or a dry run of one, was asked to do.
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
    /// database. The source also names the database of the ledger, unless
    /// [`Runner::with_ledger_database`] gives another.
    ///
    /// `build` is the text that names the calling program on every row of the ledger. The macro
    /// [`runner!`](crate::runner) fills it in from the calling package.
    #[must_use]
    pub fn new(client: Client, source: Source, build: impl Into<String>) -> Self {
        let ledger_database = source.settings().ledger_database().to_string();
        Self {
            client,
            source,
            build: build.into(),
            label: String::new(),
            ledger_database,
        }
    }

    /// Sets the label that every row of a run holds, and the lock too. It is empty unless set,
    /// and it is stored as given.
    #[must_use]
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// Keeps the ledger and the lock of this runner in the database `name`, in place of the one
    /// that the source's settings name. Every command of the runner uses it.
    ///
    /// It is for runs that work on different data: tests that run side by side on one server, and
    /// one source on targets that each keep their ledger under a name of their own.
    ///
    /// The name follows the rule of the setting `ledger_database`: the letters `A` to `Z` and `a`
    /// to `z`, digits and underscores, not empty, and no digit first.
    ///
    /// **A ledger of its own is a lock of its own.** Two runs with different ledger databases do
    /// not see each other's lock or each other's rows. So two such runs that change the same
    /// tables are not kept apart, and neither knows what the other applied. Give every runner that
    /// works on the same data the same name, because a runner with another name finds an empty
    /// ledger, and its `up` would send every migration again.
    ///
    /// In the example each test also has a database of its own for its tables. A migration that
    /// names its tables without a database makes them in the database of the client (checked with
    /// ClickHouse 27.1.1.785 and version 0.15.3 of `clickhouse` on 23 December 2026).
    ///
    /// ```no_run
    /// use housemartin::UpCommand;
    /// use housemartin::clickhouse::Client;
    ///
    /// /// Gives one test a database and a ledger of its own, and applies the migrations there.
    /// async fn migrated(test: &str) -> Result<Client, Box<dyn std::error::Error>> {
    ///     let server = Client::default().with_url("http://localhost:8123");
    ///     server
    ///         .query(&format!("CREATE DATABASE IF NOT EXISTS {test}"))
    ///         .execute()
    ///         .await?;
    ///     // A migration that names its tables without a database makes them in this one.
    ///     let client = server.with_database(test);
    ///     let source = housemartin::read_folder("migrations")?;
    ///     housemartin::runner!(client.clone(), source)
    ///         .with_ledger_database(format!("{test}_ledger"))?
    ///         .up(UpCommand::All)
    ///         .await?;
    ///     Ok(client)
    /// }
    /// ```
    ///
    /// # Errors
    ///
    /// [`RunError::BadLedgerDatabase`] when the name breaks the rule. No request is sent.
    pub fn with_ledger_database(mut self, name: impl Into<String>) -> Result<Self, RunError> {
        let name = name.into();
        if !Settings::is_ledger_database_name(&name) {
            return Err(RunError::BadLedgerDatabase { value: name });
        }
        self.ledger_database = name;
        Ok(self)
    }

    /// Applies the pending migrations of the source and returns the plan that it carried out.
    /// The first run on a target creates the ledger, so there is no step before it.
    ///
    /// The run reads its lock before each row that it writes and before it releases the lock. When
    /// the lock is no longer its own, because it was cleared or replaced while the run was alive,
    /// the run stops and ends with [`RunError::LockLost`].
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
        self.run(Command::Up(command), None).await
    }

    /// Reverts applied migrations with the down that the ledger holds, and returns the plan that
    /// it carried out. The source is used for its settings only. For a down that needs
    /// confirmation, use [`Runner::prepare_down`] instead.
    ///
    /// The run reads its lock before each row that it writes and before it releases the lock. When
    /// the lock is no longer its own, because it was cleared or replaced while the run was alive,
    /// the run stops and ends with [`RunError::LockLost`].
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
        self.run(Command::Down(command), None).await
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
    /// The run reads its lock before it writes the row and before it releases the lock. When the
    /// lock is no longer its own, because it was cleared or replaced while the run was alive, the
    /// run stops and ends with [`RunError::LockLost`].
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
        self.under_lock(async |run| resolve::record(run, statement, resolution).await)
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
    /// call it by itself after `locked`. When the run of the lock is alive after all, it stops
    /// with [`RunError::LockLost`] when it next reads its lock. That does not make it safe: between
    /// a read of the lock and the write that follows it nothing holds the lock, so two runs can
    /// still write to the ledger at once, both may write the same sequence number, and the next
    /// reader refuses the ledger with `duplicate-sequence-number`.
    ///
    /// Known limit: nothing holds the lock between the moment `unlock` reads it and the moment it
    /// takes it over. When the named lock is released in that time and a new run takes the lock,
    /// or two people clear the same lock at once, a live run loses its lock. And when the answer
    /// to the takeover is lost, the call can fail with `request-failed` although the named lock is
    /// gone: the next run then reports `locked` with the values of the unlock's own lock.
    ///
    /// The source is used for its settings only.
    ///
    /// The unlock reads its own lock before it writes its row and before it releases the lock. When
    /// the lock is no longer its own, it stops with [`RunError::LockLost`]. If the row is not
    /// written yet, that error is inside [`RunError::UnlockNotRecorded`].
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
        self.then_release(own, async |run| {
            unlock::record(run, cleared)
                .await
                .map_err(|error| RunError::UnlockNotRecorded {
                    database: self.target().database.to_string(),
                    holder: Box::new(holder.clone()),
                    error: Box::new(error),
                })
        })
        .await
    }

    fn target(&self) -> Target<'_> {
        Target {
            client: &self.client,
            database: &self.ledger_database,
        }
    }

    /// The steps around the work of an up, a down or a resolve: the check that the server answers,
    /// the ledger's database, the lock, and the release of the lock.
    async fn under_lock<T>(
        &self,
        work: impl AsyncFnOnce(LockedRun<'_>) -> Result<T, RunError>,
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
        work: impl AsyncFnOnce(LockedRun<'_>) -> Result<T, RunError>,
    ) -> Result<T, RunError> {
        let run = LockedRun {
            runner: self,
            holder: &holder,
        };
        let outcome = work(run).await;
        let released = lock::release(self.target(), holder).await;
        outcome.and_then(|value| released.map(|()| value))
    }

    /// The first step of every run, of a status and of a dry run.
    async fn server_answers(&self) -> Result<(), RunError> {
        self.client
            .query("SELECT 1")
            .execute()
            .await
            .map_err(|error| RunError::ServerNotAnswering {
                error: error.into(),
            })
    }

    async fn run(
        &self,
        command: Command,
        prepared: Option<&PreparedDown<'_>>,
    ) -> Result<Plan, RunError> {
        self.under_lock(async |run| {
            let (mut writer, state) = LedgerWriter::open(run).await?;
            let plan = command.plan(&self.source, &state);
            if let Some(prepared) = prepared {
                prepared.check(&writer, plan.as_ref().ok()).await?;
            }
            let plan = plan?;
            parse_check::check(&self.client, &plan, command.section()).await?;
            statement::carry_out(&mut writer, &plan, command.section()).await?;
            Ok(plan)
        })
        .await
    }
}
