//! The lock of a target: a table in the ledger's database whose existence is the lock, and whose
//! comment says who holds it.

use clickhouse::sql::Identifier;

use super::error::{LockHolder, RunError, request_failed};
use super::{Runner, Target};

/// Takes the lock by creating its table. The statement has no `IF NOT EXISTS`, so the server
/// creates the table for one run only.
pub(super) async fn take(runner: &Runner) -> Result<LockHolder, RunError> {
    let target = runner.target();
    let holder = this_run(runner).await?;
    // A table needs a column, and the Null engine keeps nothing that is written to it.
    let created = target
        .client
        .query("CREATE TABLE ?.lock (held UInt8) ENGINE = Null COMMENT ?")
        .bind(Identifier(target.database))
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
            database: target.database.to_string(),
            holder: Box::new(holder_in(&comment)),
        }),
        Ok(None) | Err(_) => Err(request_failed("take the lock")(error)),
    }
}

/// Takes over the lock that `named` names. One statement replaces the table of the lock, because
/// between a `DROP TABLE` and a `CREATE TABLE` another run could take the lock. Returns what the
/// new lock says about this run, and the comment of the lock that it replaced, as it was read.
pub(super) async fn take_over(
    runner: &Runner,
    named: &LockHolder,
) -> Result<(LockHolder, String), RunError> {
    let target = runner.target();
    let Some(comment_read) = read_comment(target)
        .await
        .map_err(request_failed("read the lock"))?
    else {
        return Err(RunError::NotLocked {
            database: target.database.to_string(),
        });
    };
    let held = holder_in(&comment_read);
    if held != *named {
        return Err(RunError::LockDiffers {
            database: target.database.to_string(),
            holder: Box::new(held),
        });
    }
    let own = this_run(runner).await?;
    // Known limit: nothing holds the lock between the read above and this statement. When the lock
    // that was named is released in that time and a new run takes the lock, or two unlocks clear
    // the same lock at once, this replaces the lock of a live run. And when the server replaces the
    // table and its answer is lost, the named lock is gone and this run's own lock stays.
    target
        .client
        .query("REPLACE TABLE ?.lock (held UInt8) ENGINE = Null COMMENT ?")
        .bind(Identifier(target.database))
        .bind(comment(&own))
        .execute()
        .await
        .map_err(request_failed("take the lock over"))?;
    Ok((own, comment_read))
}

/// What the comment of the lock says about this run.
async fn this_run(runner: &Runner) -> Result<LockHolder, RunError> {
    let (user, since) = runner
        .client
        .query("SELECT currentUser(), toString(now64(3, 'UTC'))")
        .fetch_one::<(String, String)>()
        .await
        .map_err(request_failed("read the user and the time for the lock"))?;
    Ok(LockHolder {
        user,
        since,
        build: runner.build.clone(),
        label: runner.label.clone(),
    })
}

/// The comment of the lock's table, or `None` when there is no such table.
async fn read_comment(target: Target<'_>) -> Result<Option<String>, clickhouse::error::Error> {
    target
        .client
        .query("SELECT comment FROM system.tables WHERE database = ? AND name = 'lock'")
        .bind(target.database)
        .fetch_optional::<String>()
        .await
}

/// Who a comment says holds the lock. No run writes a comment that is not this JSON, so the holder
/// is then left empty.
fn holder_in(comment: &str) -> LockHolder {
    serde_json::from_str(comment).unwrap_or_default()
}

/// Releases the lock of this run. `holder` is what that lock says, and the error gives it when the
/// release fails, so that a person can clear the lock.
pub(super) async fn release(target: Target<'_>, holder: LockHolder) -> Result<(), RunError> {
    target
        .client
        .query("DROP TABLE ?.lock")
        .bind(Identifier(target.database))
        .execute()
        .await
        .map_err(|error| RunError::LockNotReleased {
            database: target.database.to_string(),
            holder: Box::new(holder),
            error: error.into(),
        })
}

#[expect(
    clippy::expect_used,
    reason = "a struct of four strings can always be written as JSON"
)]
fn comment(holder: &LockHolder) -> String {
    serde_json::to_string(holder).expect("a struct of four strings is written as JSON")
}
