//! What a case in `statements/` expects, and how the core's result is compared with it.

use housemartin_core::Source;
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
    statements: Vec<String>,
}

impl From<&Source> for ExpectedStatements {
    fn from(source: &Source) -> Self {
        Self {
            migrations: source
                .migrations()
                .iter()
                .map(|migration| ExpectedMigration {
                    file: migration.file_name().to_string(),
                    statements: migration
                        .statements()
                        .iter()
                        .map(|statement| statement.text().to_string())
                        .collect(),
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
