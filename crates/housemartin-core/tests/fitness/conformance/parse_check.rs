//! What a case in `parse-check/` holds: the text of one statement, and that text without its
//! data. Also how the core's answer is compared with it.

use housemartin_core::without_data_after_values;
use serde::Deserialize;

/// The file `statement.json` of a case.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StatementFile {
    text: String,
}

/// The file `expected.json` of a case.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ExpectedCut {
    // Without this attribute a case that leaves the key out reads as `null`.
    #[serde(deserialize_with = "Option::deserialize")]
    without_data: Option<String>,
}

pub(super) fn cut_problems(statement: &StatementFile, expected: &ExpectedCut) -> Vec<String> {
    let actual = without_data_after_values(&statement.text);
    let mut problems = Vec::new();
    if actual != expected.without_data.as_deref() {
        problems.push(format!(
            "expected {:?}, got {actual:?}",
            expected.without_data
        ));
    }
    problems
}
