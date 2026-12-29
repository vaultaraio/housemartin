//! The lock of a target: a table in the ledger's database whose existence is the lock, and whose
//! comment says who holds it.

use clickhouse::sql::Identifier;

use super::Target;
use super::error::{LockHolder, RunError, StatementWithNoOutcome, request_failed};
use super::request_error::RequestError;

/// Takes the lock by creating its table. The statement has no `IF NOT EXISTS`, so the server
/// creates the table for one run only.
pub(super) async fn take(target: &Target<'_>) -> Result<LockHolder, RunError> {
    let holder = this_run(target).await?;
    // A table needs a column, and the Null engine keeps nothing that is written to it.
    let created = target
        .client
        .query("CREATE TABLE ?.lock (held UInt8) ENGINE = Null COMMENT ?")
        .bind(Identifier(target.ledger_database))
        .bind(comment(&holder))
        .execute()
        .await;
    let Err(error) = created else {
        return Ok(holder);
    };
    // The server refuses the table for many reasons. Only a table that is there means a lock.
    // Known limit: when the server made the table and its answer was lost, the run reports its own
    // lock as held by another run. The lock then stays, so no other run can change the target.
    match read_comment(target).await {
        Ok(Some(comment)) => Err(RunError::Locked {
            database: target.ledger_database.to_string(),
            holder: Box::new(holder_in(&comment)),
        }),
        Ok(None) | Err(_) => Err(request_failed("take the lock")(error)),
    }
}

/// What a run found when its lock was no longer its own.
pub(super) struct LostLock {
    database: String,
    holder: Box<LockHolder>,
    found: Option<Box<LockHolder>>,
}

impl LostLock {
    /// The error of the run. `statement` is the one that was sent and has no outcome row, if there
    /// is one.
    pub(super) fn into_error(self, statement: Option<StatementWithNoOutcome>) -> RunError {
        RunError::LockLost {
            database: self.database,
            holder: self.holder,
            found: self.found,
            statement: statement.map(Box::new),
        }
    }
}

/// What stopped a step that only the holder of the lock may take.
pub(super) enum StepError {
    /// The lock is no longer the one of this run.
    LockLost(LostLock),
    /// The read of the lock failed, or the request of the step itself.
    Request(clickhouse::error::Error),
}

impl From<clickhouse::error::Error> for StepError {
    fn from(error: clickhouse::error::Error) -> Self {
        Self::Request(error)
    }
}

/// Reads the lock and says whether it still holds what this run wrote in it.
// Known limit: nothing holds the lock between this read and the request that follows it. An unlock
// in that time is not seen: the run can still write a row with a sequence number that the unlock
// used, or drop a lock that is not its own.
pub(super) async fn check(target: &Target<'_>, own: &LockHolder) -> Result<(), StepError> {
    let found = read_comment(target)
        .await?
        .map(|comment| holder_in(&comment));
    if found.as_ref() == Some(own) {
        return Ok(());
    }
    Err(StepError::LockLost(LostLock {
        database: target.ledger_database.to_string(),
        holder: Box::new(own.clone()),
        found: found.map(Box::new),
    }))
}

/// Takes over the lock that `named` names. One statement replaces the table of the lock, because
/// between a `DROP TABLE` and a `CREATE TABLE` another run could take the lock. Returns what the
/// new lock says about this run, and the comment of the lock that it replaced, as it was read.
pub(super) async fn take_over(
    target: &Target<'_>,
    named: &LockHolder,
) -> Result<(LockHolder, String), RunError> {
    let comment_read = read_comment(target)
        .await
        .map_err(request_failed("read the lock"))?;
    let Some(comment_read) = comment_read else {
        return Err(RunError::NotLocked {
            database: target.ledger_database.to_string(),
        });
    };
    let held = holder_in(&comment_read);
    if held != *named {
        return Err(RunError::LockDiffers {
            database: target.ledger_database.to_string(),
            holder: Box::new(held),
        });
    }
    let own = this_run(target).await?;
    // Known limit: nothing holds the lock between the read above and this statement. When the lock
    // that was named is released in that time and a new run takes the lock, or two unlocks clear
    // the same lock at once, this replaces the lock of a live run. And when the server replaces the
    // table and its answer is lost, the named lock is gone and this run's own lock stays.
    target
        .client
        .query("REPLACE TABLE ?.lock (held UInt8) ENGINE = Null COMMENT ?")
        .bind(Identifier(target.ledger_database))
        .bind(comment(&own))
        .execute()
        .await
        .map_err(request_failed("take the lock over"))?;
    Ok((own, comment_read))
}

/// What the comment of the lock says about this run.
async fn this_run(target: &Target<'_>) -> Result<LockHolder, RunError> {
    let (user, since) = target
        .client
        .query("SELECT currentUser(), toString(now64(3, 'UTC'))")
        .fetch_one::<(String, String)>()
        .await
        .map_err(request_failed("read the user and the time for the lock"))?;
    Ok(LockHolder {
        user,
        since,
        build: target.build.to_string(),
        label: target.label.to_string(),
    })
}

/// The comment of the lock's table, or `None` when the server shows no such table.
async fn read_comment(target: &Target<'_>) -> Result<Option<String>, clickhouse::error::Error> {
    target
        .client
        .query("SELECT comment FROM system.tables WHERE database = ? AND name = 'lock'")
        .bind(target.ledger_database)
        .fetch_optional::<String>()
        .await
}

/// Who holds the lock, or `None` when there is no lock. It changes nothing. It is an error when
/// there is a lock that the database user may not see.
pub(super) async fn holder(target: &Target<'_>) -> Result<Option<LockHolder>, RunError> {
    let comment = read_comment(target)
        .await
        .map_err(request_failed("read the lock"))?;
    if let Some(comment) = comment {
        return Ok(Some(holder_in(&comment)));
    }
    // The server hides a table from a user with no right on it, so there can be a lock although no
    // comment was found. A read of the table itself then fails, and the server names the right that
    // the user lacks (checked on ClickHouse 27.1.1.785 on 23 December 2026). The read asks for no
    // rows, because only the answer matters.
    let answer = target
        .client
        .query("SELECT held FROM ?.lock LIMIT 0")
        .bind(Identifier(target.ledger_database))
        .execute()
        .await
        .map_err(RequestError::from);
    match answer {
        Err(error) if !error.is_unknown_table_or_database() => Err(RunError::RequestFailed {
            purpose: "read the table of the lock",
            error,
        }),
        // There is no lock, or a run took it after the comment was read. The first read stands.
        Ok(()) | Err(_) => Ok(None),
    }
}

/// Who a comment says holds the lock. No run writes a comment that is not this JSON, so the holder
/// is then left empty.
fn holder_in(comment: &str) -> LockHolder {
    serde_json::from_str(comment).unwrap_or_default()
}

/// Releases the lock of this run. `holder` is what that lock says, and the error gives it when the
/// release fails, so that a person can clear the lock. A lock that is no longer this run's own is
/// left alone.
pub(super) async fn release(target: &Target<'_>, holder: LockHolder) -> Result<(), RunError> {
    drop_own(target, &holder)
        .await
        .map_err(|error| match error {
            StepError::LockLost(lost) => lost.into_error(None),
            StepError::Request(error) => RunError::LockNotReleased {
                database: target.ledger_database.to_string(),
                holder: Box::new(holder),
                error: error.into(),
            },
        })
}

async fn drop_own(target: &Target<'_>, own: &LockHolder) -> Result<(), StepError> {
    check(target, own).await?;
    target
        .client
        .query("DROP TABLE ?.lock")
        .bind(Identifier(target.ledger_database))
        .execute()
        .await?;
    Ok(())
}

#[expect(
    clippy::expect_used,
    reason = "a struct of four strings can always be written as JSON"
)]
fn comment(holder: &LockHolder) -> String {
    serde_json::to_string(holder).expect("a struct of four strings is written as JSON")
}
