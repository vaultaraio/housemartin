//! The parts of a message that more than one error shares, or that depend on what an error holds.

use super::{LockHolder, StatementWithNoOutcome};
use crate::run::RequestError;

pub(super) const HOW_TO_NAME_A_CLUSTER: &str = "name the cluster with `--cluster <NAME>` on the command line, the variable HOUSEMARTIN_CLUSTER or `Runner::with_cluster` in a program";

/// How a ledger was made, when that is not how it is used now.
pub(super) fn other_way(cluster: Option<&str>) -> String {
    match cluster {
        None => format!("with a cluster named, and none is named now; {HOW_TO_NAME_A_CLUSTER}"),
        Some(cluster) => format!(
            "on one server, and the cluster `{cluster}` is named now; no command turns it into the ledger of a cluster, so drop or rename that ledger's database on that server and then, with the cluster named, record the applied migrations again with `adopt --to <VERSION>` on the command line or `Runner::adopt` in a program; the rows of the old ledger are not carried over"
        ),
    }
}

pub(super) fn in_backticks(names: &[String]) -> String {
    format!("`{}`", names.join("`, `"))
}

pub(super) fn holder_text(holder: &LockHolder) -> String {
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
pub(super) fn how_it_failed(answer: &RequestError) -> &'static str {
    if answer.error_code == 0 {
        "got no answer from the server, so it may still be running"
    } else {
        "failed"
    }
}

pub(super) fn second_answer(answer: Option<&RequestError>) -> String {
    answer.map_or_else(String::new, |answer| {
        format!("\nits answer for the statement without its data: {answer}")
    })
}

pub(super) fn unrecorded_outcome(answer: Option<&RequestError>, error: &RequestError) -> String {
    match answer {
        None => format!(
            "The server answered it with no error. The attempt to record that failed with {error}"
        ),
        Some(answer) => format!(
            "The statement request failed with {answer}\nThe attempt to record that failed with {error}"
        ),
    }
}

pub(super) fn found_lock(found: Option<&LockHolder>) -> String {
    found.map_or_else(
        || String::from("no lock is there now"),
        |holder| format!("the lock that is there now says {}", holder_text(holder)),
    )
}

/// What a lost lock leaves for a person to do. With no statement the words are about this run only,
/// because a `resolve` that stopped has recorded nothing and its statement still waits.
pub(super) fn left_to_resolve(statement: Option<&StatementWithNoOutcome>) -> String {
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
