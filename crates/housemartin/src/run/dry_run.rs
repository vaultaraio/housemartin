//! A dry run lets the caller review the plan after the server parses it and before anything changes.
//! A prepared down also ties confirmation to the exact plan the caller saw.

use housemartin_core::{DownCommand, Plan, UpCommand};

use super::error::{RunError, request_failed};
use super::{Command, Runner, Target, ledger, parse_check};

#[derive(Debug, PartialEq, Eq, clickhouse::Row, serde::Deserialize)]
struct DownTarget {
    current_database: String,
    ledger_uuid: String,
}

async fn identify(target: &Target<'_>) -> Result<Option<DownTarget>, RunError> {
    target
        .client
        .query(
            "SELECT currentDatabase() AS current_database, toString(uuid) AS ledger_uuid \
             FROM system.tables WHERE database = ? AND name = 'ledger' AND notEmpty(uuid) LIMIT 1",
        )
        .bind(target.ledger_database)
        .fetch_optional()
        .await
        .map_err(request_failed("identify the ledger for the down"))
}

/// A caller can review this down without holding the lock, so another run may go ahead.
#[derive(Debug)]
pub struct PreparedDown<'a> {
    runner: &'a Runner,
    command: DownCommand,
    plan: Plan,
    last: u64,
    target: Option<DownTarget>,
}

impl PreparedDown<'_> {
    /// Show this plan to the person who will confirm the down.
    #[must_use]
    pub fn plan(&self) -> &Plan {
        &self.plan
    }

    pub(super) async fn check_target(&self, target: &Target<'_>) -> Result<(), RunError> {
        if identify(target).await? != self.target {
            return Err(RunError::DownChanged);
        }
        Ok(())
    }

    pub(super) async fn check(
        &self,
        writer: &ledger::LedgerWriter<'_>,
        plan: Option<&Plan>,
    ) -> Result<(), RunError> {
        self.check_target(writer.target).await?;
        let current = (writer.last_sequence_number(), plan);
        if current != (self.last, Some(&self.plan)) {
            return Err(RunError::DownChanged);
        }
        Ok(())
    }

    /// Runs the confirmed down once on the runner that prepared it. An empty plan returns
    /// immediately, even if another run has since applied migrations.
    ///
    /// # Errors
    ///
    /// The runner checks the database and ledger before taking the lock. Under the lock it
    /// checks both again, along with the last sequence number and the plan. Any change,
    /// including a plan now refused, gives [`RunError::DownChanged`].
    /// The other errors and the consequences of dropping the future are those of [`Runner::down`].
    pub async fn execute(self) -> Result<Plan, RunError> {
        if self.plan.migrations().is_empty() {
            return Ok(self.plan);
        }
        self.runner
            .run(Command::Down(self.command), Some(&self))
            .await
    }
}

impl Runner {
    /// Prepares a down for confirmation without taking the lock or changing the target.
    /// Show [`PreparedDown::plan`] and call [`PreparedDown::execute`] only after confirmation.
    ///
    /// # Errors
    ///
    /// In addition to the errors of [`Runner::dry_run_down`], the runner returns
    /// [`RunError::RequestFailed`] if it cannot read the database or ledger identity.
    /// A nonempty plan requires a visible, nonzero ledger UUID or preparation ends with
    /// [`RunError::LedgerNotIdentified`].
    pub async fn prepare_down(&self, command: DownCommand) -> Result<PreparedDown<'_>, RunError> {
        let selected = self.target().await?;
        // A ledger replaced during the parse check must not give its identity to the old plan.
        let target = identify(&selected).await?;
        let (plan, last) = self.preview(&selected, Command::Down(command)).await?;
        if target.is_none() && !plan.migrations().is_empty() {
            return Err(RunError::LedgerNotIdentified {
                database: self.ledger_database.clone(),
            });
        }
        Ok(PreparedDown {
            runner: self,
            command,
            plan,
            last,
            target,
        })
    }

    /// Shows what [`Runner::up`] with this command would do: returns the plan that the `up` would
    /// carry out, or the error that would end the `up` before its first statement.
    ///
    /// Its steps are the check that the server answers, the read of the ledger, the plan and the
    /// parse check, in which the server parses every statement of the plan and runs none.
    ///
    /// **It changes nothing:** it creates no database and no table, takes no lock, writes no row
    /// and sends no statement of a migration. A target with no ledger reads as an empty ledger, as
    /// [`Runner::status`] reads it.
    ///
    /// **It does not look at the lock.** A lock that is held does not refuse it, so the `up` itself
    /// can still be refused with `locked`. [`Runner::status`] shows who holds the lock.
    ///
    /// **It is a look, and it can be out of date.** The `up` reads the ledger again under the lock,
    /// and makes the plan and the parse check again. While another run is alive, the ledger can
    /// hold a statement that is started and has no outcome yet, and the dry run then ends with
    /// `statement-waiting-for-a-person` although that statement is running. So before a
    /// [`Runner::resolve`], look with [`Runner::status`] for a holder of the lock, make sure that
    /// no run is alive, and check the target.
    ///
    /// **A plan does not promise that the `up` succeeds**, for two reasons:
    ///
    /// - The server parses a statement and does not run it, so a statement that it can parse can
    ///   still fail when it runs, for example when it names a table that does not exist.
    /// - A dry run does not check that the database user has the rights that the `up` needs: the
    ///   rights on the ledger's database for the ledger and the lock, and the rights that each
    ///   statement needs. So the `up` can still end with `request-failed` or with
    ///   `statement-failed`.
    ///
    /// # What it needs
    ///
    /// The database user needs `SELECT` on the table `ledger` of the ledger's database, or on that
    /// database, and no other right. A ledger that the user may not read is an error,
    /// `request-failed`, and never an empty ledger (checked on ClickHouse 27.1.1.785 on 23 December
    /// 2026). The `up` itself needs more, as said above.
    ///
    /// # Example
    ///
    /// ```no_run
    /// # use housemartin::{Runner, UpCommand};
    /// # async fn example(runner: Runner) -> Result<(), Box<dyn std::error::Error>> {
    /// let plan = runner.dry_run_up(UpCommand::All).await?;
    ///
    /// for migration in plan.migrations() {
    ///     println!("would apply {} {}", migration.version().get(), migration.name());
    ///     for statement in migration.statements() {
    ///         println!("{}", statement.text());
    ///     }
    /// }
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// What would end the `up` before its first statement: [`RunError::ServerNotAnswering`] when
    /// the server does not answer, [`RunError::RequestFailed`] when the read of the ledger fails,
    /// [`RunError::Ledger`] for a ledger that the core refuses, [`RunError::Plan`] when the `up` is
    /// refused and [`RunError::StatementNotParsed`] when a statement does not pass the parse check.
    /// [`RunError::DatabaseDiffers`] or [`RunError::LedgerNotBound`] means the runner could not
    /// verify the ledger for this database. It is never [`RunError::Locked`].
    /// [`RunError::kind`] names the error.
    pub async fn dry_run_up(&self, command: UpCommand) -> Result<Plan, RunError> {
        self.dry_run(Command::Up(command)).await
    }

    /// Shows what [`Runner::down`] with this command would do: returns the plan of the stored downs
    /// that the `down` would send, or the error that would end the `down` before its first
    /// statement. The source is used for its settings only.
    ///
    /// It changes nothing and does not look at the lock. It is a look that can be out of date, and
    /// its plan does not promise that the `down` succeeds. [`Runner::dry_run_up`] says more about
    /// each of these, and about what a dry run needs.
    ///
    /// # Errors
    ///
    /// What would end the `down` before its first statement: [`RunError::ServerNotAnswering`] when
    /// the server does not answer, [`RunError::RequestFailed`] when the read of the ledger fails,
    /// [`RunError::Ledger`] for a ledger that the core refuses, [`RunError::Plan`] when the `down`
    /// is refused and [`RunError::StatementNotParsed`] when a statement does not pass the parse
    /// check. The same database checks apply as for [`Runner::dry_run_up`].
    /// It is never [`RunError::Locked`]. [`RunError::kind`] names the error.
    pub async fn dry_run_down(&self, command: DownCommand) -> Result<Plan, RunError> {
        self.dry_run(Command::Down(command)).await
    }

    async fn dry_run(&self, command: Command) -> Result<Plan, RunError> {
        let target = self.target().await?;
        let (plan, _) = self.preview(&target, command).await?;
        Ok(plan)
    }

    async fn preview(
        &self,
        target: &Target<'_>,
        command: Command,
    ) -> Result<(Plan, u64), RunError> {
        let (ledger, last) = ledger::read_state(target).await?;
        let plan = command.plan(&self.source, &ledger)?;
        parse_check::check(&target.client, &plan, command.section()).await?;
        Ok((plan, last))
    }
}
