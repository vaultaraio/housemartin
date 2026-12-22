//! The lock of a target: a table in the ledger's database whose existence is the lock, and whose
//! comment says who holds it.

use clickhouse::sql::Identifier;

use super::Target;
use super::error::{LockHolder, RunError, request_failed};

/// Takes the lock by creating its table. The statement has no `IF NOT EXISTS`, so the server
/// creates the table for one run only.
pub(super) async fn take(target: Target<'_>, build: &str, label: &str) -> Result<(), RunError> {
    let (user, since) = target
        .client
        .query("SELECT currentUser(), toString(now64(3, 'UTC'))")
        .fetch_one::<(String, String)>()
        .await
        .map_err(request_failed("read the user and the time for the lock"))?;
    let holder = LockHolder {
        user,
        since,
        build: build.to_string(),
        label: label.to_string(),
    };
    // A table needs a column, and the Null engine keeps nothing that is written to it.
    let created = target
        .client
        .query("CREATE TABLE ?.lock (held UInt8) ENGINE = Null COMMENT ?")
        .bind(Identifier(target.database))
        .bind(comment(&holder))
        .execute()
        .await;
    let Err(error) = created else {
        return Ok(());
    };
    // The server refuses the table for many reasons. Only a table that is there means a lock.
    // Known limit: when the server made the table and its answer was lost, the run reports its own
    // lock as held by another run. The lock then stays, so no other run can change the target.
    let held = target
        .client
        .query("SELECT comment FROM system.tables WHERE database = ? AND name = 'lock'")
        .bind(target.database)
        .fetch_optional::<String>()
        .await;
    match held {
        // No run writes a comment that is not this JSON, so the holder is then left empty.
        Ok(Some(comment)) => Err(RunError::Locked {
            database: target.database.to_string(),
            holder: serde_json::from_str(&comment).unwrap_or_default(),
        }),
        Ok(None) | Err(_) => Err(request_failed("take the lock")(error)),
    }
}

pub(super) async fn release(target: Target<'_>) -> Result<(), RunError> {
    target
        .client
        .query("DROP TABLE ?.lock")
        .bind(Identifier(target.database))
        .execute()
        .await
        .map_err(|error| RunError::LockNotReleased {
            database: target.database.to_string(),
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
