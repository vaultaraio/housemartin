//! Why a run, a status or a dry run ended before its end, or why a runner refused a name. Each
//! message says what happened and then what to do next, and ends with the server's text where there
//! is one, because that text can be many lines long.

use housemartin_core::{LedgerError, PlanError, ResolveError, Section};

/// What a request gave in place of a success: the server's error, or the client's error when no
/// answer came.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct RequestError {
    /// The server's error code, read from the start of its text. It is 0 when the text does not
    /// start with `Code: N.`, which is also the case when no answer came.
    pub error_code: u32,
    /// The server's error text. When no answer came it is the client's error, followed by each of
    /// its causes, joined with `": "`.
    pub message: String,
}

impl From<clickhouse::error::Error> for RequestError {
    fn from(error: clickhouse::error::Error) -> Self {
        let message = match error {
            clickhouse::error::Error::BadResponse(text) => text,
            other => with_causes(&other),
        };
        let error_code = message
            .strip_prefix("Code: ")
            .and_then(|rest| rest.split_once('.'))
            .and_then(|(code, _)| code.parse().ok())
            .unwrap_or(0);
        Self {
            error_code,
            message,
        }
    }
}

/// The text of an error and then of each of its causes. The client's text often ends with its first
/// cause already, which is then not repeated.
fn with_causes(error: &dyn std::error::Error) -> String {
    let mut message = error.to_string();
    for cause in std::iter::successors(error.source(), |cause| cause.source()) {
        let cause = cause.to_string();
        if !message.ends_with(&cause) {
            message.push_str(": ");
            message.push_str(&cause);
        }
    }
    message
}

/// The server's error code for a table that does not exist. Checked on ClickHouse 27.1.1.785 on
/// 23 December 2026.
const UNKNOWN_TABLE: u32 = 60;

/// The server's error code for a database that does not exist. Checked on ClickHouse 27.1.1.785 on
/// 23 December 2026. The server also gives this code, even to `SELECT 1`, when the database that
/// the client itself names does not exist. A status or a dry run then ends at its first step,
/// before a read could take that answer for a missing ledger's database.
const UNKNOWN_DATABASE: u32 = 81;

impl RequestError {
    /// Whether the server says that the database or the table of the request does not exist.
    pub(super) fn is_unknown_table_or_database(&self) -> bool {
        matches!(self.error_code, UNKNOWN_TABLE | UNKNOWN_DATABASE)
    }
}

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

/// Why a run, a status or a dry run ended before its end, or why a runner refused a name before any
/// run.
///
/// The text of a message is for people and may change. [`RunError::kind`] is the error's stable
/// name in the format.
///
/// Some fields are in a `Box`: each holder of a lock, the `answer` of
/// [`RunError::OutcomeNotWritten`], the `error` of [`RunError::UnlockNotRecorded`] and the
/// `statement` of [`RunError::LockLost`]. A pattern cannot go into a `Box` (checked with Rust
/// 1.99.1 on 23 December 2026), so bind the field and then read what it holds.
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
    /// The first request of a run, of a status or of a dry run, which checks that the server
    /// answers, failed.
    #[error(
        "the check that the server answers failed, so nothing was changed; check the address, the credentials and the database of the client, and that the server runs: {error}"
    )]
    ServerNotAnswering {
        /// What the request gave.
        error: RequestError,
    },
    /// A request that a run, a status or a dry run sends for itself failed.
    #[error(
        "could not {purpose}; the command ended there and sent no statement after it, so correct the cause and run the command again: {error}"
    )]
    RequestFailed {
        /// What the request was for. It completes the words "could not".
        purpose: &'static str,
        /// What the request gave.
        error: RequestError,
    },
    /// Another run holds the lock of the target.
    #[error(
        "another run holds the lock in the ledger's database `{database}`: {}; nothing was changed; if that run is alive, wait for it, and if it is dead, make sure that no run is alive, then clear the lock with `unlock`, which takes these four values",
        four_values(.holder)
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
        "the lock in the ledger's database `{database}` is not the one that was named, so it was not cleared and nothing was changed; it says {}; if that run is alive, wait for it, and if it is dead, make sure that no run is alive, then call `unlock` with these four values",
        four_values(.holder)
    )]
    LockDiffers {
        /// The ledger's database, which holds the table of the lock.
        database: String,
        /// What the lock on the server says about its run.
        holder: Box<LockHolder>,
    },
    /// An unlock cleared the lock that was named, and then a step of it failed.
    #[error(
        "the lock that was named is cleared ({}), but the unlock then failed, and the ledger may hold no row `unlocked` for it; do not unlock it again, because a second unlock would not find that lock, and that lock no longer stops an `up` or a `down`; the failure: {}",
        four_values(.holder), failure_text(.error)
    )]
    UnlockNotRecorded {
        /// The ledger's database.
        database: String,
        /// What the cleared lock said about its run.
        holder: Box<LockHolder>,
        /// The failure of the step.
        error: Box<RunError>,
    },
    /// The run did its work and then could not release the lock.
    #[error(
        "the run did its work, but its lock in the ledger's database `{database}` ({}) could not be released; make sure that no run is alive, then clear it with `unlock`, which takes these four values; the server's answer: {error}",
        four_values(.holder)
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
    /// The statement cannot be resolved.
    #[error(transparent)]
    Resolve(#[from] ResolveError),
    /// A statement of the plan did not pass the parse check, so nothing was sent.
    #[error(
        "statement {position} of the {} of migration {version} (`{name}`) did not pass the parse check; nothing was sent and no row was written, so correct the statement in its file and run the command again{}; the server's answer: {answer}{}",
        .section.name(), stored_down_advice(*.section, *.version, *.position),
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
        "statement {position} of the {} of migration {version} (`{name}`) failed, with query id `{query_id}`; the ledger records it as unknown, and no up or down runs until a person checks on the target whether the statement ran and records that with resolve, which takes version {version}, section {} and position {position}; the server's answer: {answer}",
        .section.name(), .section.name()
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
        /// The query id under which the server ran the statement.
        query_id: String,
        /// What the request gave.
        answer: RequestError,
    },
    /// A statement was sent, and the row of its outcome could not be written.
    #[error(
        "statement {position} of the {} of migration {version} (`{name}`) was sent with query id `{query_id}`, and the ledger shows it as started; no up or down runs until a person checks on the target whether it ran and records that with resolve, which takes version {version}, section {} and position {position}; {}",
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
        /// The query id under which the server ran the statement.
        query_id: String,
        /// What the statement gave when it failed. `None` when the server answered it with no
        /// error.
        answer: Option<Box<RequestError>>,
        /// Why the row could not be written.
        error: RequestError,
    },
    /// The lock of the run was cleared or replaced while the run was alive, so the run stopped.
    #[error(
        "the lock of this run in the ledger's database `{database}` ({}) was cleared or replaced while the run was alive, most likely by an `unlock`; {}; the run stopped there: it wrote nothing more to the ledger, sent no further statement and left alone any lock that is there; {}",
        four_values(.holder), found_lock(.found.as_deref()),
        left_to_resolve(.statement.as_deref())
    )]
    LockLost {
        /// The ledger's database, which holds the table of the lock.
        database: String,
        /// What this run wrote in the lock about itself.
        holder: Box<LockHolder>,
        /// What the lock that was found in its place says. `None` when no lock was found.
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
    /// The query id under which the server ran the statement.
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
            Self::RequestFailed { .. } => "request-failed",
            Self::Locked { .. } => "locked",
            Self::NotLocked { .. } => "not-locked",
            Self::LockDiffers { .. } => "lock-differs",
            Self::UnlockNotRecorded { .. } => "unlock-not-recorded",
            Self::LockNotReleased { .. } => "lock-not-released",
            Self::Ledger(error) => error.kind(),
            Self::Plan(error) => error.kind(),
            Self::Resolve(error) => error.kind(),
            Self::StatementNotParsed { .. } => "statement-not-parsed",
            Self::StatementFailed { .. } => "statement-failed",
            Self::OutcomeNotWritten { .. } => "outcome-not-written",
            Self::LockLost { .. } => "lock-lost",
        }
    }
}

/// Turns the client's error for a request of a run, of a status or of a dry run into
/// [`RunError::RequestFailed`].
pub(super) fn request_failed(
    purpose: &'static str,
) -> impl FnOnce(clickhouse::error::Error) -> RunError {
    move |error| RunError::RequestFailed {
        purpose,
        error: error.into(),
    }
}

/// The four values of a holder, as every message writes them.
fn four_values(holder: &LockHolder) -> String {
    let LockHolder {
        user,
        since,
        build,
        label,
    } = holder;
    format!("user `{user}`, since {since} UTC, build `{build}`, label `{label}`")
}

/// A failure inside another message. A failed request is told without its own advice to run the
/// command again, which would be wrong there.
fn failure_text(failure: &RunError) -> String {
    match failure {
        RunError::RequestFailed { purpose, error } => format!("could not {purpose}: {error}"),
        other => other.to_string(),
    }
}

/// Only a down can be a stored one, and the error does not know whether an `up` or a `down`
/// checked it, so for every down the message gives the way out for a stored one too.
fn stored_down_advice(section: Section, version: u64, position: u32) -> String {
    match section {
        Section::Up => String::new(),
        Section::Down => format!(
            ", or, if it is a statement of a stored down, which cannot be corrected, revert it by hand and record it with resolve as ran, which takes version {version}, section {} and position {position}",
            section.name()
        ),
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
            "the server answered it with no error, but that could not be written to the ledger: {error}"
        ),
        Some(answer) => format!(
            "the server answered it with an error, and that could not be written to the ledger; the server's answer to the statement: {answer}\nwhy the row was not written: {error}"
        ),
    }
}

fn found_lock(found: Option<&LockHolder>) -> String {
    found.map_or_else(
        || String::from("no lock is there now"),
        |holder| format!("the lock that is there now says {}", four_values(holder)),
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
        |answer| format!("the server's answer to the statement: {answer}"),
    );
    format!(
        "statement {position} of the {section} of migration {version} (`{name}`) was sent with query id `{query_id}`, and the ledger shows it as started; no up or down runs until a person checks on the target whether it ran and records that with resolve, which takes version {version}, section {section} and position {position}; {answer}"
    )
}
