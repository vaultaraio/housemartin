//! A dry run: what an `up` or a `down` would do on a target, so that a person can see what would be
//! sent, and whether the server can parse it, before anything changes.

use housemartin_core::{DownCommand, Plan, UpCommand};

use super::error::RunError;
use super::{Command, Runner, ledger, parse_check};

impl Runner {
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
    /// It is never [`RunError::Locked`]. [`RunError::kind`] names the error.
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
    /// check. It is never [`RunError::Locked`]. [`RunError::kind`] names the error.
    pub async fn dry_run_down(&self, command: DownCommand) -> Result<Plan, RunError> {
        self.dry_run(Command::Down(command)).await
    }

    /// The steps of a run that change nothing, on a ledger that is read without creating it.
    async fn dry_run(&self, command: Command) -> Result<Plan, RunError> {
        self.server_answers().await?;
        let ledger = ledger::read_state(self.target()).await?;
        let plan = command.plan(&self.source, &ledger)?;
        parse_check::check(&self.client, &plan, command.section()).await?;
        Ok(plan)
    }
}
