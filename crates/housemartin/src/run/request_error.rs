//! What one request gave in place of a success, read in the same way for every step, and the codes
//! of the server that the runner acts on, such as the one for a table that does not exist.

/// What a request gave in place of a success: the server's error, or the client's error when no
/// answer came.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct RequestError {
    /// The server's error code, read from the start of its text. It is 0 when the text does not
    /// start with `Code: N.`, which is also the case when no answer came.
    pub error_code: u32,
    /// This includes the server's text or the client's error and its causes, joined with `": "`.
    /// A parse failure without an error code also names the statement and includes any earlier
    /// refusal of the whole text.
    pub message: String,
}

impl From<clickhouse::error::Error> for RequestError {
    fn from(error: clickhouse::error::Error) -> Self {
        Self::of(&error)
    }
}

impl RequestError {
    fn of(error: &clickhouse::error::Error) -> Self {
        let message = match error {
            clickhouse::error::Error::BadResponse(text) => text.clone(),
            other => with_causes(other),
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

/// Whether nobody can tell if the server carried out the request: no error code of the server came
/// back, or its code says that not every server of the quorum confirmed a write in time.
pub(super) fn got_no_answer(error: &clickhouse::error::Error) -> bool {
    matches!(RequestError::of(error).error_code, 0 | QUORUM_NOT_CONFIRMED)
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

/// The server's error code for a write that some server of its quorum did not confirm within
/// `insert_quorum_timeout`. Checked on ClickHouse 27.1.1.785 on 31 December 2026.
const QUORUM_NOT_CONFIRMED: u32 = 319;

/// The server's error code for a request that the user has no right for. Checked on ClickHouse
/// 27.1.1.785 on 31 December 2026.
const ACCESS_DENIED: u32 = 497;

/// The server's error code for a table that does not exist. Checked on ClickHouse 27.1.1.785 on
/// 23 December 2026.
const UNKNOWN_TABLE: u32 = 60;

/// The server's error code for a database that does not exist. Checked on ClickHouse 27.1.1.785 on
/// 23 December 2026. The server also gives this code, even to `SELECT 1`, when the database that
/// the client itself names does not exist. A status, a history or a dry run then ends at its
/// first step, before a read could take that answer for a missing ledger's database.
const UNKNOWN_DATABASE: u32 = 81;

impl RequestError {
    /// Whether the server says that the user has no right for the request.
    pub(super) fn is_access_denied(&self) -> bool {
        self.error_code == ACCESS_DENIED
    }

    /// Whether the server says that the database or the table of the request does not exist.
    pub(super) fn is_unknown_table_or_database(&self) -> bool {
        matches!(self.error_code, UNKNOWN_TABLE | UNKNOWN_DATABASE)
    }
}
