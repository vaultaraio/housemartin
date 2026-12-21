//! What a case in `checksum/` expects, and how the core's result is compared with it.

use housemartin_core::Source;
use serde::Deserialize;

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ExpectedChecksums {
    migrations: Vec<ExpectedChecksum>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpectedChecksum {
    file: String,
    checksum: String,
}

impl From<&Source> for ExpectedChecksums {
    fn from(source: &Source) -> Self {
        Self {
            migrations: source
                .migrations()
                .iter()
                .map(|migration| ExpectedChecksum {
                    file: migration.file_name().to_string(),
                    checksum: migration.checksum().to_string(),
                })
                .collect(),
        }
    }
}

pub(super) fn checksum_problems(source: &Source, expected: &ExpectedChecksums) -> Vec<String> {
    let mut problems = Vec::new();
    if expected.migrations.is_empty() {
        problems.push("the case lists no migration".to_string());
    }
    let actual = ExpectedChecksums::from(source);
    if actual != *expected {
        problems.push(format!("expected {expected:?}, got {actual:?}"));
    }
    problems
}
