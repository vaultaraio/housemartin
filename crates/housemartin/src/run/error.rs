//! Errors explain what stopped the runner and what to check next. A failed statement gives what its
//! request gave first. The others keep the server's answer last because it can span many lines.

use housemartin_core::{LedgerError, PlanError, ResolveError, Section};

use super::request_error::RequestError;
use super::revision::LedgerRevision;

/// Who holds the lock: what the comment of the lock's table says.
/// [`Runner::unlock`](crate::Runner::unlock) takes it to name the lock that it clears.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct LockHolder {
    /// The database user of the run that took the lock.
    pub user: String,
    /// The server's clock in UTC when the lock was taken.
    pub since: String,
    /// The build of the run that took the lock.
    pub build: String,
    /// The label of the run that took the lock.
    pub label: String,
}

/// Why a run, a status, a history or a dry run ended before its end, or why a runner refused a
/// name before any run.
///
/// The text of a message is for people and may change. [`RunError::kind`] is the error's stable
/// name in the format.
///
/// A `Box` holds each lock holder, the `answer` of [`RunError::OutcomeNotWritten`], the
/// `revision` of [`RunError::StatementFailed`], the `error` of [`RunError::UnlockNotRecorded`] or
/// [`RunError::DownInterrupted`] and the `statement` of [`RunError::LockLost`]. Bind the box first,
/// then match its contents (checked with Rust 1.99.1 on 23 December 2026).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum RunError {
    /// The name that was given to the runner for the ledger's database breaks the rule for it. No
    /// request was sent.
    #[error(
        "the name \"{value}\" that was given to the runner for the ledger's database breaks the rule for it, so no request was sent; use only the letters A to Z and a to z, digits and underscores, at least one of them, and do not start with a digit"
    )]
    BadLedgerDatabase {
        /// The name as it was given.
        value: String,
    },
    /// The first request of a run, of a status, of a history or of a dry run, which checks that
    /// the server answers, failed.
    #[error(
        "the check that the server answers failed, so nothing was changed; check the address, the credentials and the database of the client, and that the server runs: {error}"
    )]
    ServerNotAnswering {
        /// What the request gave.
        error: RequestError,
    },
    /// No cluster was named, and the server is part of a cluster that has other servers too.
    /// Nothing was changed.
    #[error(
        "no cluster is named, and the server is part of a cluster with other servers ({}), so nothing was changed; {}",
        in_backticks(.clusters), HOW_TO_NAME_A_CLUSTER
    )]
    ClusterNotNamed {
        /// The clusters that hold the server and at least one more, by name.
        clusters: Vec<String>,
    },
    /// The ledger was made with a cluster named and none is named now, or the other way round.
    /// Nothing was changed.
    #[error(
        "nothing was changed: the ledger in {database:?} has the engine {engine}, so it was made {}",
        other_way(.cluster.as_deref())
    )]
    ClusterDiffers {
        /// The database that holds the ledger.
        database: String,
        /// The cluster that is named now.
        cluster: Option<String>,
        /// The engine of the table `ledger`.
        engine: String,
    },
    /// The check of all servers of the cluster failed, as when one is down. Nothing was changed.
    #[error(
        "the check that every server of the cluster `{cluster}` answers failed, so nothing was changed; a run needs every server of the cluster alive, so check the name of the cluster and that each of its servers runs: {error}"
    )]
    ClusterNotWhole {
        /// The cluster that is named.
        cluster: String,
        /// What the request gave.
        error: RequestError,
    },
    /// A request that a run, a status, a history or a dry run sends for itself failed.
    #[error(
        "could not {purpose}. Check `status` and the target before proceeding. The request failed with {error}"
    )]
    RequestFailed {
        /// What the request was for. It completes the words "could not".
        purpose: &'static str,
        /// What the request gave.
        error: RequestError,
    },
    /// The server selected a different current database from the one recorded by the ledger.
    #[error(
        "the current database is {current:?}, but the ledger in {database:?} belongs to {expected:?}. Select {expected:?} or check which ledger to use"
    )]
    DatabaseDiffers {
        /// The database that holds the ledger.
        database: String,
        /// The database selected by the server.
        current: String,
        /// The current database recorded on the ledger.
        expected: String,
    },
    /// The runner cannot read a database binding it recognizes on the ledger.
    #[error(
        "the ledger in {database:?} has no recognized database binding. The current database is {current:?}. Verify the original database before following the recovery steps in the README"
    )]
    LedgerNotBound {
        /// The database that holds the ledger.
        database: String,
        /// The database selected by the server.
        current: String,
    },
    /// Another run holds the lock of the target.
    #[error(
        "another run holds the lock in the ledger's database `{database}`: {}; nothing was changed; make sure that no run is alive and all requests have ended before using `unlock`, which takes these four values",
        holder_text(.holder)
    )]
    Locked {
        /// The ledger's database, which holds the table of the lock.
        database: String,
        /// What the table of the lock says about its run.
        holder: Box<LockHolder>,
    },
    /// An unlock found no lock on the target. A server also shows none to a database user with no
    /// right on the ledger's database.
    #[error(
        "there is no lock to clear that this runner can see in the ledger's database `{database}`, so nothing was changed; no unlock is needed, unless a run was refused with `locked`: then check that this runner has the server, the ledger's database and the database user of that run"
    )]
    NotLocked {
        /// The ledger's database, where the unlock looked for the lock.
        database: String,
    },
    /// The lock of the target is not the one that an unlock named.
    #[error(
        "a different run holds the lock in `{database}` ({}). The lock was left in place and nothing was changed. Check `status` and verify who holds the lock",
        holder_text(.holder)
    )]
    LockDiffers {
        /// The ledger's database, which holds the table of the lock.
        database: String,
        /// What the lock on the server says about its run.
        holder: Box<LockHolder>,
    },
    /// An unlock cleared the lock that was named, and then a step of it failed.
    #[error(
        "the lock that was named is cleared ({}). The ledger may hold no row `unlocked` for it. Check `status`. The named lock is gone, so do not unlock it again. The failure was {}",
        holder_text(.holder), .error
    )]
    UnlockNotRecorded {
        /// The ledger's database.
        database: String,
        /// What the cleared lock said about its run.
        holder: Box<LockHolder>,
        /// The failure of the step.
        error: Box<RunError>,
    },
    /// The run did its work and could not confirm release of the lock.
    #[error(
        "the run finished its work but could not confirm release of the lock in `{database}` ({}). Check `status`. If this lock remains, make sure that no run is alive and all requests have ended before using `unlock`, which takes these four values. The request failed with {error}",
        holder_text(.holder)
    )]
    LockNotReleased {
        /// The ledger's database, which holds the table of the lock.
        database: String,
        /// What this run wrote in the lock about itself.
        holder: Box<LockHolder>,
        /// What the request gave.
        error: RequestError,
    },
    /// The rows of the ledger were read, and they break a rule of the format.
    #[error(transparent)]
    Ledger(#[from] LedgerError),
    /// The command is refused.
    #[error(transparent)]
    Plan(#[from] PlanError),
    /// A prepared down no longer matches the target or the plan.
    #[error(
        "the target or the plan for the down changed after the preview. This run reverted nothing. Check the target and preview the down again before confirming it"
    )]
    DownChanged,
    /// The reviewed ledger is missing, unverifiable or has changed.
    #[error(
        "the reviewed ledger revision has changed or could not be verified. Check status again and inspect the target before resolving"
    )]
    LedgerChanged,
    /// The down failed after the runner accepted its plan under the lock.
    /// The original error keeps its kind even when only the lock release failed.
    #[error(
        "planned down to version {version_to_keep}, confirmed reverted versions {reverted:?} ({} of {planned}). {}\n{error}",
        .reverted.len(), if .reverted.len() == *.planned {
            "The planned down is complete. Check `status` and inspect the lock."
        } else {
            "Repeating a count can revert more migrations. Check `status` and inspect the target for unconfirmed changes first."
        }
    )]
    DownInterrupted {
        /// This is the highest applied version the plan would keep, or zero if none would remain.
        version_to_keep: u64,
        /// This lists only versions whose closing rows this run confirmed, in order.
        /// A write may have succeeded even if its answer was lost.
        reverted: Vec<u64>,
        /// The original plan called for this many reversions.
        planned: usize,
        /// Match this error to inspect the original failure.
        #[source]
        error: Box<RunError>,
    },
    /// A down cannot be prepared because the ledger's table has no visible, nonzero UUID.
    #[error(
        "cannot identify the ledger in database `{database}` for confirmation. Check that the ledger has a nonzero UUID visible in system.tables and preview the down again"
    )]
    LedgerNotIdentified {
        /// The database in which the runner read the ledger.
        database: String,
    },
    /// The statement cannot be resolved.
    #[error(transparent)]
    Resolve(#[from] ResolveError),
    /// The server refused the final parse request. The runner sent no statement for execution.
    #[error(
        "statement {position} of the {} of migration {version} (`{name}`) failed the parse check, so no migration statement was sent for execution and no ledger row was written. Check the SQL and the database user's limits, including `max_query_size`. The server answered {answer}{}",
        .section.name(),
        second_answer(.answer_without_data.as_ref())
    )]
    StatementNotParsed {
        /// The version of the migration.
        version: u64,
        /// The name of the migration.
        name: String,
        /// The section of the statement.
        section: Section,
        /// The place of the statement in its section.
        position: u32,
        /// What the server answered to the whole text.
        answer: RequestError,
        /// What the server answered to the text without its data, when the statement holds data.
        answer_without_data: Option<RequestError>,
    },
    /// A statement was sent and failed. The ledger records it as unknown.
    #[error(
        "statement {position} of the {} of migration {version} (`{name}`) {}: {answer}\nIts query id is `{query_id}`. No `up` or `down` runs until `resolve` records whether it ran: version {version}, section {}, position {position}",
        .section.name(), how_it_failed(.answer), .section.name()
    )]
    StatementFailed {
        /// The version of the migration.
        version: u64,
        /// The name of the migration.
        name: String,
        /// The section of the statement.
        section: Section,
        /// The place of the statement in its section.
        position: u32,
        /// The runner assigned this query id to this attempt.
        query_id: String,
        /// What the request gave.
        answer: RequestError,
        /// The ledger revision after the outcome row of this statement, to give to
        /// [`Runner::resolve`](crate::Runner::resolve). `None` when the run could not identify the
        /// ledger's table.
        revision: Option<Box<LedgerRevision>>,
    },
    /// A statement was sent, and the runner could not confirm the write of its outcome.
    #[error(
        "statement {position} of the {} of migration {version} (`{name}`) was sent with query id `{query_id}`. The runner could not confirm the outcome row. Check `status`, make sure the query has stopped and inspect the target. If the statement still needs a resolution, use `resolve` with the reviewed ledger revision and version {version}, section {} and position {position}. {}",
        .section.name(), .section.name(), unrecorded_outcome(.answer.as_deref(), .error)
    )]
    OutcomeNotWritten {
        /// The version of the migration.
        version: u64,
        /// The name of the migration.
        name: String,
        /// The section of the statement.
        section: Section,
        /// The place of the statement in its section.
        position: u32,
        /// The runner assigned this query id to this attempt.
        query_id: String,
        /// What the statement gave when it failed. `None` when the server answered it with no
        /// error.
        answer: Option<Box<RequestError>>,
        /// This error prevented the runner from confirming the outcome row.
        error: RequestError,
    },
    /// The lock of the run was cleared or replaced while the run was alive, or another writer wrote
    /// the row with the sequence number that the run was writing, so the run stopped.
    #[error(
        "the lock of this run in the ledger's database `{database}` ({}) was cleared or replaced while the run was alive, most likely by an `unlock`, or another writer wrote the row with the sequence number that this run was writing; {}; the run stopped there: it wrote nothing more to the ledger, sent no further statement and left alone any lock that is not its own; {}",
        holder_text(.holder), found_lock(.found.as_deref()),
        left_to_resolve(.statement.as_deref())
    )]
    LockLost {
        /// The ledger's database, which holds the table of the lock.
        database: String,
        /// What this run wrote in the lock about itself.
        holder: Box<LockHolder>,
        /// What the lock that was found says, which is what `holder` says when the run's own lock
        /// is still there. `None` when no lock was found.
        found: Option<Box<LockHolder>>,
        /// The statement that was sent and has no outcome row. `None` when no statement is left to
        /// resolve.
        statement: Option<Box<StatementWithNoOutcome>>,
    },
}

/// A statement that a run sent and whose outcome the ledger does not hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatementWithNoOutcome {
    /// The version of the migration.
    pub version: u64,
    /// The name of the migration.
    pub name: String,
    /// The section of the statement.
    pub section: Section,
    /// The place of the statement in its section.
    pub position: u32,
    /// The runner assigned this query id to this attempt.
    pub query_id: String,
    /// What the statement gave when it failed. `None` when the server answered it with no error.
    pub answer: Option<RequestError>,
}

// Clippy's lint `result_large_err` warns in a caller's own crate, for each function there that
// returns this error, once the error is 128 bytes or more. From that size on, the line below fails
// the build of the tests. The same lint in this crate is not enough to notice it: here it counts
// only the fields of the largest variant, and in a caller's crate the size of the whole type. (Both
// measured with clippy 0.1.99 on 23 December 2026.)
#[cfg(test)]
const _: () = assert!(size_of::<RunError>() < 128);

impl RunError {
    /// The error's stable kind name, such as `locked`. An error of the ledger, of the plan or of a
    /// resolve has the kind that the core gives it. A bad name of the ledger's database has the kind
    /// that the core gives the same fault in the settings file.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::BadLedgerDatabase { .. } => "bad-ledger-database",
            Self::ServerNotAnswering { .. } => "server-not-answering",
            Self::ClusterNotNamed { .. } => "cluster-not-named",
            Self::ClusterDiffers { .. } => "cluster-differs",
            Self::ClusterNotWhole { .. } => "cluster-not-whole",
            Self::RequestFailed { .. } => "request-failed",
            Self::DatabaseDiffers { .. } => "database-differs",
            Self::LedgerNotBound { .. } => "ledger-not-bound",
            Self::Locked { .. } => "locked",
            Self::NotLocked { .. } => "not-locked",
            Self::LockDiffers { .. } => "lock-differs",
            Self::UnlockNotRecorded { .. } => "unlock-not-recorded",
            Self::LockNotReleased { .. } => "lock-not-released",
            Self::Ledger(error) => error.kind(),
            Self::Plan(error) => error.kind(),
            Self::DownChanged => "down-changed",
            Self::LedgerChanged => "ledger-changed",
            Self::DownInterrupted { error, .. } => error.kind(),
            Self::LedgerNotIdentified { .. } => "ledger-not-identified",
            Self::Resolve(error) => error.kind(),
            Self::StatementNotParsed { .. } => "statement-not-parsed",
            Self::StatementFailed { .. } => "statement-failed",
            Self::OutcomeNotWritten { .. } => "outcome-not-written",
            Self::LockLost { .. } => "lock-lost",
        }
    }
}

/// Turns the client's error for a request of a run, of a status, of a history or of a dry run
/// into [`RunError::RequestFailed`].
pub(super) fn request_failed(
    purpose: &'static str,
) -> impl FnOnce(clickhouse::error::Error) -> RunError {
    move |error| RunError::RequestFailed {
        purpose,
        error: error.into(),
    }
}

const HOW_TO_NAME_A_CLUSTER: &str = "name the cluster with `--cluster <NAME>` on the command line, the variable HOUSEMARTIN_CLUSTER or `Runner::with_cluster` in a program";

/// How a ledger was made, when that is not how it is used now.
fn other_way(cluster: Option<&str>) -> String {
    match cluster {
        None => format!("with a cluster named, and none is named now; {HOW_TO_NAME_A_CLUSTER}"),
        Some(cluster) => format!(
            "on one server, and the cluster `{cluster}` is named now; no command turns it into the ledger of a cluster yet"
        ),
    }
}

fn in_backticks(names: &[String]) -> String {
    format!("`{}`", names.join("`, `"))
}

fn holder_text(holder: &LockHolder) -> String {
    let LockHolder {
        user,
        since,
        build,
        label,
    } = holder;
    format!("user `{user}`, since {since} UTC, build `{build}`, label `{label}`")
}

/// An error code of 0 means that ClickHouse sent no error: the reply was lost, or something
/// between the runner and the server wrote it.
fn how_it_failed(answer: &RequestError) -> &'static str {
    if answer.error_code == 0 {
        "got no answer from the server, so it may still be running"
    } else {
        "failed"
    }
}

fn second_answer(answer: Option<&RequestError>) -> String {
    answer.map_or_else(String::new, |answer| {
        format!("\nits answer for the statement without its data: {answer}")
    })
}

fn unrecorded_outcome(answer: Option<&RequestError>, error: &RequestError) -> String {
    match answer {
        None => format!(
            "The server answered it with no error. The attempt to record that failed with {error}"
        ),
        Some(answer) => format!(
            "The statement request failed with {answer}\nThe attempt to record that failed with {error}"
        ),
    }
}

fn found_lock(found: Option<&LockHolder>) -> String {
    found.map_or_else(
        || String::from("no lock is there now"),
        |holder| format!("the lock that is there now says {}", holder_text(holder)),
    )
}

/// What a lost lock leaves for a person to do. With no statement the words are about this run only,
/// because a `resolve` that stopped has recorded nothing and its statement still waits.
fn left_to_resolve(statement: Option<&StatementWithNoOutcome>) -> String {
    let Some(statement) = statement else {
        return String::from(
            "every statement that the run sent has its outcome in the ledger, so this run left no statement to resolve; look at the target with `status`, which shows who holds the lock now and what the ledger holds",
        );
    };
    let StatementWithNoOutcome {
        version,
        name,
        section,
        position,
        query_id,
        answer,
    } = statement;
    let section = section.name();
    let answer = answer.as_ref().map_or_else(
        || String::from("the server answered it with no error"),
        |answer| format!("the statement request failed with {answer}"),
    );
    format!(
        "statement {position} of the {section} of migration {version} (`{name}`) was sent with query id `{query_id}`. This run left it as started. Check `status`, make sure the query has stopped and inspect the target. If it still needs a resolution, use `resolve` with the reviewed ledger revision and version {version}, section {section} and position {position}. For this attempt, {answer}"
    )
}
