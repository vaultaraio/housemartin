//! The result that a case in `read/`, `statements/`, `ledger/`, `plan/` or `resolve/` expects:
//! what the core accepted, or one error.

use std::fmt;

use serde::Deserialize;

use super::error::ExpectedError;

/// The result a case expects: what the core accepts, shaped as `A`, or one error.
#[derive(Debug, Deserialize)]
pub(super) enum Expected<A> {
    #[serde(rename = "ok")]
    Accepted(A),
    #[serde(rename = "error")]
    Refused(ExpectedError),
}

pub(super) fn refused_problems<E>(error: &E, expected: &ExpectedError) -> Vec<String>
where
    E: fmt::Display,
    ExpectedError: for<'error> From<&'error E>,
{
    let mut problems = Vec::new();
    let actual = ExpectedError::from(error);
    if actual != *expected {
        problems.push(format!("expected {expected:?}, got {actual:?}"));
    }
    let message = error.to_string();
    for detail in expected.shown_details() {
        if !message.contains(&detail) {
            problems.push(format!("the message {message:?} does not show {detail:?}"));
        }
    }
    problems
}
