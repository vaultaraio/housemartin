//! The lock table keeps runs apart.

use clickhouse::sql::Identifier;

use super::Target;
use super::error::{LockHolder, RunError, StatementWithNoOutcome, request_failed};
use super::request_error::RequestError;

/// Takes the lock by creating its table. The statement has no `IF NOT EXISTS`, so the server
/// creates the table for one run only.
pub(super) async fn take(target: &Target<'_>) -> Result<LockHolder, RunError> {
    let holder = this_run(target).await?;
    let created = target
        .client
        .query("CREATE TABLE ?.lock (held UInt8) ENGINE = Null COMMENT ?")
        .bind(Identifier(target.ledger_database))
        .bind(comment(&holder))
        .execute()
        .await
        .map_err(request_failed("take the lock"));
    let Err(error) = created else {
        return Ok(holder);
    };
    // The server refuses the table for many reasons. Only a table that is there means a lock.
    // Known limit: when the server made the table and its answer was lost, the run reports its own
    // lock as held by another run. The lock then stays, so no other run can change the target.
    match read_comment(target).await {
        Ok(Some(comment)) => {
            let database = target.ledger_database.to_string();
            let holder = holder_in(&comment);
            Err(RunError::Locked {
                database,
                holder: Box::new(holder),
            })
        }
        Ok(None) | Err(_) => Err(error),
    }
}

/// What a run finds in the place of its lock when it stops. It can be the run's own lock, when
/// another writer stored a row and left the lock alone.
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
    /// The lock is no longer the one of this run, or another writer took the number of its row.
    LockLost(LostLock),
    /// The read of the lock failed, or the request of the step itself.
    Request(clickhouse::error::Error),
}

impl From<clickhouse::error::Error> for StepError {
    fn from(error: clickhouse::error::Error) -> Self {
        Self::Request(error)
    }
}

/// Reads the lock as it is now, for a run that wrote `own` in it.
pub(super) async fn found_now(
    target: &Target<'_>,
    own: &LockHolder,
) -> Result<LostLock, clickhouse::error::Error> {
    let found = read_comment(target)
        .await?
        .map(|comment| holder_in(&comment));
    Ok(LostLock {
        database: target.ledger_database.to_string(),
        holder: Box::new(own.clone()),
        found: found.map(Box::new),
    })
}

/// Reads the lock and says whether it still holds what this run wrote in it.
// An unlock can clear it between this read and the next row, and another writer can then use the
// same sequence number. The writer finds that out when it reads its row back.
pub(super) async fn check(target: &Target<'_>, own: &LockHolder) -> Result<(), StepError> {
    let now = found_now(target, own).await?;
    if now.found.as_deref() == Some(own) {
        return Ok(());
    }
    Err(StepError::LockLost(now))
}

async fn read_named(target: &Target<'_>, named: &LockHolder) -> Result<String, RunError> {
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
    Ok(comment_read)
}

/// Gives this run's new holder and the comment of the named lock, which it has replaced.
pub(super) async fn take_over(
    target: &Target<'_>,
    named: &LockHolder,
) -> Result<(LockHolder, String), RunError> {
    let own = this_run(target).await?;
    target.check_ledger_before_takeover().await?;
    let comment_read = read_named(target, named).await?;
    // Known limit: a lost answer can hide a completed replacement.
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

/// An unreadable comment gives an empty holder, because the lock is there all the same.
fn holder_in(comment: &str) -> LockHolder {
    serde_json::from_str(comment).unwrap_or_default()
}

pub(super) async fn release(target: &Target<'_>, holder: LockHolder) -> Result<(), RunError> {
    let released: Result<(), StepError> = async {
        check(target, &holder).await?;
        target
            .client
            .query("DROP TABLE ?.lock")
            .bind(Identifier(target.ledger_database))
            .execute()
            .await?;
        Ok(())
    }
    .await;
    released.map_err(|error| match error {
        StepError::LockLost(lost) => lost.into_error(None),
        StepError::Request(error) => RunError::LockNotReleased {
            database: target.ledger_database.to_string(),
            holder: Box::new(holder),
            error: error.into(),
        },
    })
}

#[expect(
    clippy::expect_used,
    reason = "a struct of four strings can always be written as JSON"
)]
fn comment(holder: &LockHolder) -> String {
    serde_json::to_string(holder).expect("a struct of four strings is written as JSON")
}
