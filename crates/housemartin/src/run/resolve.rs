//! A `resolve`: one row `resolved` that records a person's word on a statement. The requests that
//! read and check a ledger revision are here too.

use housemartin_core::{LedgerState, RowKind, StatementToResolve};

use super::error::RunError;
use super::ledger::{LedgerWriter, NewRow, row_not_written};
use super::revision::LedgerRevision;
use super::{LockedRun, Target, ledger};

/// What a person says about a statement, after checking on the target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Resolution {
    /// The statement ran. The next `up` or `down` leaves it out and goes on after it.
    Ran,
    /// The statement did not run. The next `up` or `down` sends it again.
    NotRun,
}

impl LedgerRevision {
    // A lost reply to the optional identity check must withhold the revision without
    // hiding a readable ledger. Reading the rows and verifying their binding are mandatory.
    async fn ledger_uuid(target: &Target<'_>) -> Option<String> {
        let table = ledger::identify(target).await.ok()??;
        (table.current_database == target.current_database).then_some(table.ledger_uuid)
    }

    // One read of the identity is enough: the run holds the lock and has just written row `last`,
    // and writers must stop before a table is replaced. A status holds no lock, so it reads twice.
    pub(super) async fn after_row(target: &Target<'_>, last: u64) -> Option<Self> {
        let uuid = Self::ledger_uuid(target).await?;
        Some(Self { uuid, last })
    }

    pub(super) async fn read(target: &Target<'_>) -> Result<(LedgerState, Option<Self>), RunError> {
        Self::with_rows(target, ledger::read_state(target)).await
    }

    // The identity is read before and after the rows. A table that replaces the ledger in between
    // must never give its identity to the old rows, even at the same sequence number.
    pub(super) async fn with_rows<T>(
        target: &Target<'_>,
        read: impl Future<Output = Result<(T, u64), RunError>>,
    ) -> Result<(T, Option<Self>), RunError> {
        let before = Self::ledger_uuid(target).await;
        let (rows, last) = read.await?;
        let revision = match before {
            Some(uuid) if Self::ledger_uuid(target).await.as_ref() == Some(&uuid) => {
                Some(Self { uuid, last })
            }
            _ => None,
        };
        Ok((rows, revision))
    }

    pub(super) async fn check_identity(&self, target: &Target<'_>) -> Result<(), RunError> {
        if Self::ledger_uuid(target).await.as_ref() != Some(&self.uuid) {
            return Err(RunError::LedgerChanged);
        }
        Ok(())
    }

    pub(super) async fn record(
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
            section: statement.section.name(),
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
