//! A `resolve`: one row `resolved` that records a person's word on a statement.

use housemartin_core::{LedgerState, RowKind, StatementToResolve};

use super::error::RunError;
use super::ledger::{LedgerWriter, NewRow, row_not_written};
use super::{LockedRun, Target, ledger};

/// What a person says about a statement, after checking on the target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Resolution {
    /// The statement ran. The next `up` or `down` leaves it out and goes on after it.
    Ran,
    /// The statement did not run. The next `up` or `down` sends it again.
    NotRun,
}

/// The table identity and last checked sequence number from one status or history.
/// `Display` and `FromStr` use the same `UUID:LAST` text as the command line.
/// Keep it with the statement and resolution until [`super::Runner::resolve`] records them.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LedgerRevision {
    uuid: String,
    last: u64,
}

impl std::fmt::Display for LedgerRevision {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "{}:{}", self.uuid, self.last)
    }
}

/// A revision needs both the table identity and the complete sequence number.
#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
#[error("use the nonzero ledger UUID and last sequence number from status as UUID:LAST")]
pub struct InvalidLedgerRevision;

impl std::str::FromStr for LedgerRevision {
    type Err = InvalidLedgerRevision;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let (uuid, sequence) = text.split_once(':').ok_or(InvalidLedgerRevision)?;
        if uuid.len() != 36
            || uuid == "00000000-0000-0000-0000-000000000000"
            || !uuid.bytes().enumerate().all(|(i, byte)| match i {
                8 | 13 | 18 | 23 => byte == b'-',
                _ => byte.is_ascii_hexdigit(),
            })
            || !sequence.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err(InvalidLedgerRevision);
        }
        let last = sequence.parse().map_err(|_| InvalidLedgerRevision)?;
        Ok(Self {
            uuid: uuid.to_ascii_lowercase(),
            last,
        })
    }
}

impl LedgerRevision {
    // A lost reply to the optional identity check must withhold the revision without
    // hiding a readable ledger. Reading the rows and verifying their binding are mandatory.
    async fn ledger_uuid(target: &Target<'_>) -> Option<String> {
        let table = ledger::identify(target).await.ok()??;
        (table.current_database == target.current_database).then_some(table.ledger_uuid)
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
