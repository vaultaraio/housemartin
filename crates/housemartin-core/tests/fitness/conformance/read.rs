//! What a case in `read/` expects of a source that the core accepts, and how the core's result is
//! compared with it.

use housemartin_core::{FormatVersion, Numbering, Source};
use serde::Deserialize;

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ExpectedSource {
    settings: ExpectedSettings,
    migrations: Vec<ExpectedMigration>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpectedSettings {
    format: u64,
    numbering: ExpectedNumbering,
    one_statement_per_migration: bool,
    ledger_database: String,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum ExpectedNumbering {
    Counter,
    Timestamp,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpectedMigration {
    version: u64,
    name: String,
    file: String,
}

impl From<&Source> for ExpectedSource {
    fn from(source: &Source) -> Self {
        let settings = source.settings();
        Self {
            settings: ExpectedSettings {
                format: match settings.format() {
                    FormatVersion::V1 => 1,
                },
                numbering: match settings.numbering() {
                    Numbering::Counter => ExpectedNumbering::Counter,
                    Numbering::Timestamp => ExpectedNumbering::Timestamp,
                },
                one_statement_per_migration: settings.one_statement_per_migration(),
                ledger_database: settings.ledger_database().to_string(),
            },
            migrations: source
                .migrations()
                .iter()
                .map(|migration| ExpectedMigration {
                    version: migration.version().get(),
                    name: migration.name().to_string(),
                    file: migration.file_name().to_string(),
                })
                .collect(),
        }
    }
}

pub(super) fn accepted_problems(source: &Source, expected: &ExpectedSource) -> Vec<String> {
    let mut problems = Vec::new();
    let actual = ExpectedSource::from(source);
    if actual != *expected {
        problems.push(format!("expected {expected:?}, got {actual:?}"));
    }
    problems
}
