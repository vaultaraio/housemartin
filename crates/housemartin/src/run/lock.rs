//! The lock table keeps runs apart. The guard lets only one run at a time replace or release it.

use clickhouse::sql::Identifier;

use super::Target;
use super::error::{LockHolder, RunError, StatementWithNoOutcome, request_failed};
use super::request_error::RequestError;

pub(super) async fn is_guarded(target: &Target<'_>) -> Result<bool, RunError> {
    // A lost answer to a release can leave a guard even when no lock remains.
    // Read the table directly because the server can hide it in system.tables.
    let guard = target
        .client
        .query("SELECT held FROM ?.lock_guard LIMIT 0")
        .bind(Identifier(target.ledger_database))
        .execute()
        .await
        .map_err(RequestError::from);
    match guard {
        Ok(()) => Ok(true),
        Err(error) if error.is_unknown_table_or_database() => Ok(false),
        Err(error) => Err(RunError::RequestFailed {
            purpose: "check the lock guard",
            error,
        }),
    }
}

async fn check_guard(target: &Target<'_>) -> Result<(), RunError> {
    if is_guarded(target).await? {
        return Err(RunError::LockGuarded {
            database: target.ledger_database.to_string(),
        });
    }
    Ok(())
}

// A delayed unlock may still be checking the new holder. Retry only a
// confirmed conflict. Never retry after a missing answer.
async fn after_contention<T, F>(attempt: impl Fn() -> F) -> Result<T, RunError>
where
    F: Future<Output = Result<T, RunError>>,
{
    for _ in 0..3 {
        match attempt().await {
            Err(RunError::LockGuarded { .. }) => continue,
            outcome => return outcome,
        }
    }
    attempt().await
}

/// Takes the lock by creating its table. The statement has no `IF NOT EXISTS`, so the server
/// creates the table for one run only.
pub(super) async fn take(target: &Target<'_>) -> Result<LockHolder, RunError> {
    let holder = this_run(target).await?;
    let created = match check_guard(target).await {
        Ok(()) => target
            .client
            .query("CREATE TABLE ?.lock (held UInt8) ENGINE = Null COMMENT ?")
            .bind(Identifier(target.ledger_database))
            .bind(comment(&holder))
            .execute()
            .await
            .map_err(request_failed("take the lock")),
        Err(error @ RunError::LockGuarded { .. }) => Err(error),
        Err(error) => return Err(error),
    };
    let Err(error) = created else {
        // Another release could have left its guard behind after our first
        // check. Keep the new lock in place if the guard does not clear.
        after_contention(|| check_guard(target)).await?;
        return Ok(holder);
    };
    // The server refuses the table for many reasons. Only a table that is there means a lock.
    // Known limit: when the server made the table and its answer was lost, the run reports its own
    // lock as held by another run. The lock then stays, so no other run can change the target.
    match read_comment(target).await {
        Ok(Some(comment)) => {
            let database = target.ledger_database.to_string();
            let holder = holder_in(&comment);
            if holder.id.is_empty() {
                return Err(RunError::LockNotIdentified { database });
            }
            Err(RunError::Locked {
                guarded: is_guarded(target).await?,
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

/// Only the creator of the guard can change an existing lock. Never drop the guard
/// after losing an answer to a request that might still change the lock.
pub(super) struct Guard<'a> {
    target: &'a Target<'a>,
}

impl<'a> Guard<'a> {
    async fn take(target: &'a Target<'a>) -> Result<Self, RunError> {
        target
            .client
            .query("CREATE TABLE ?.lock_guard (held UInt8) ENGINE = Null")
            .bind(Identifier(target.ledger_database))
            .execute()
            .await
            .map_err(|cause| {
                let error = RequestError::from(cause);
                match error.error_code {
                    57 => RunError::LockGuarded {
                        database: target.ledger_database.to_string(),
                    },
                    _ => RunError::RequestFailed {
                        purpose: "guard the lock",
                        error,
                    },
                }
            })?;
        Ok(Self { target })
    }

    /// Keep the first failure even if releasing the guard also fails.
    async fn finish<T>(self, outcome: Result<T, RunError>) -> Result<T, RunError> {
        let released = self
            .target
            .client
            .query("DROP TABLE ?.lock_guard")
            .bind(Identifier(self.target.ledger_database))
            .execute()
            .await
            .map_err(request_failed("release the lock guard"));
        outcome.and_then(|value| released.map(|()| value))
    }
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
    if held.id.is_empty() {
        return Err(RunError::LockNotIdentified {
            database: target.ledger_database.to_string(),
        });
    }
    if held != *named {
        return Err(RunError::LockDiffers {
            database: target.ledger_database.to_string(),
            holder: Box::new(held),
        });
    }
    Ok(comment_read)
}

/// A stale request can wait behind a release and a new acquisition. Check again
/// inside the guard and keep it until the unlock's own lock is released.
pub(super) async fn take_over<'a>(
    target: &'a Target<'a>,
    named: &LockHolder,
) -> Result<(Guard<'a>, LockHolder, String), RunError> {
    read_named(target, named).await?;
    let own = this_run(target).await?;
    let guard = Guard::take(target).await?;
    let checked = async {
        let cleared = read_named(target, named).await?;
        target.check_ledger_before_takeover().await?;
        Ok(cleared)
    }
    .await;
    let comment_read = match checked {
        Ok(cleared) => cleared,
        Err(error) => return guard.finish(Err(error)).await,
    };
    // Known limit: a lost answer can hide a completed replacement. Leave the
    // guard for a person who can verify that the request has ended.
    target
        .client
        .query("REPLACE TABLE ?.lock (held UInt8) ENGINE = Null COMMENT ?")
        .bind(Identifier(target.ledger_database))
        .bind(comment(&own))
        .execute()
        .await
        .map_err(request_failed("take the lock over"))?;
    Ok((guard, own, comment_read))
}

/// What the comment of the lock says about this run.
async fn this_run(target: &Target<'_>) -> Result<LockHolder, RunError> {
    let (user, since, id) = target
        .client
        .query("SELECT currentUser(), toString(now64(3, 'UTC')), lower(hex(generateUUIDv4()))")
        .fetch_one::<(String, String, String)>()
        .await
        .map_err(request_failed("read the user and the time for the lock"))?;
    Ok(LockHolder {
        id,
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

/// Serde also accepts an array of fields in order. Only an object names a lock.
fn holder_in(comment: &str) -> LockHolder {
    if !comment.trim_start().starts_with('{') {
        return LockHolder::default();
    }
    let mut holder: LockHolder = serde_json::from_str(comment).unwrap_or_default();
    if holder.id.len() != 32
        || !holder.id.bytes().all(|byte| byte.is_ascii_hexdigit())
        || holder.id == "00000000000000000000000000000000"
    {
        holder.id.clear();
    }
    holder
}

pub(super) async fn release(target: &Target<'_>, holder: LockHolder) -> Result<(), RunError> {
    after_contention(|| Guard::take(target))
        .await?
        .release(holder)
        .await
}

impl Guard<'_> {
    pub(super) async fn release(self, holder: LockHolder) -> Result<(), RunError> {
        let target = self.target;
        let failed = |holder, error: clickhouse::error::Error| RunError::LockNotReleased {
            database: target.ledger_database.to_string(),
            holder: Box::new(holder),
            error: error.into(),
        };
        if let Err(error) = check(target, &holder).await {
            let failure = match error {
                StepError::LockLost(lost) => lost.into_error(None),
                StepError::Request(error) => failed(holder, error),
            };
            return self.finish(Err(failure)).await;
        }
        target
            .client
            .query("DROP TABLE ?.lock")
            .bind(Identifier(target.ledger_database))
            .execute()
            .await
            .map_err(|error| failed(holder, error))?;
        self.finish(Ok(())).await
    }
}

#[expect(
    clippy::expect_used,
    reason = "a struct of five strings can always be written as JSON"
)]
fn comment(holder: &LockHolder) -> String {
    serde_json::to_string(holder).expect("a struct of five strings is written as JSON")
}
