//! What a case in `statements/` expects, and how the core's result is compared with it.

use housemartin_core::{Down, Source, Statement};
use serde::Deserialize;

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ExpectedStatements {
    migrations: Vec<ExpectedMigration>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpectedMigration {
    file: String,
    up: Vec<String>,
    down: ExpectedDown,
}

/// A down is either its statements or the mark that there is none. A plain enum keeps an
/// irreversible migration from being read as a down with no statement.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum ExpectedDown {
    Irreversible,
    Statements(Vec<String>),
}

fn texts(statements: &[Statement]) -> Vec<String> {
    statements
        .iter()
        .map(|statement| statement.text().to_string())
        .collect()
}

impl From<&Source> for ExpectedStatements {
    fn from(source: &Source) -> Self {
        Self {
            migrations: source
                .migrations()
                .iter()
                .map(|migration| ExpectedMigration {
                    file: migration.file_name().to_string(),
                    up: texts(migration.up()),
                    down: match migration.down() {
                        Down::Statements(statements) => ExpectedDown::Statements(texts(statements)),
                        Down::Irreversible => ExpectedDown::Irreversible,
                    },
                })
                .collect(),
        }
    }
}

pub(super) fn statements_problems(source: &Source, expected: &ExpectedStatements) -> Vec<String> {
    let mut problems = Vec::new();
    if expected.migrations.is_empty() {
        problems.push("the case lists no migration".to_string());
    }
    let actual = ExpectedStatements::from(source);
    if actual != *expected {
        problems.push(format!("expected {expected:?}, got {actual:?}"));
    }
    problems
}
