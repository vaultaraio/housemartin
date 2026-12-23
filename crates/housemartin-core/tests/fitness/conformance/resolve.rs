//! What a case in `resolve/` holds: the statement that a resolve names and the migration it gives.
//! Also how the core's result is compared with it, and how the core's error becomes the error
//! that a case expects.

use housemartin_core::{MigrationState, ResolveError, Section, StatementToResolve};
use serde::Deserialize;

use super::error::ExpectedError;

/// The file `command.json` of a case: one key, `resolve`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ResolveFile {
    resolve: ResolveArguments,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ResolveArguments {
    version: u64,
    section: SectionName,
    position: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum SectionName {
    Up,
    Down,
}

impl ResolveFile {
    pub(super) fn statement(&self) -> StatementToResolve {
        let arguments = &self.resolve;
        StatementToResolve {
            version: arguments.version,
            section: match arguments.section {
                SectionName::Up => Section::Up,
                SectionName::Down => Section::Down,
            },
            position: arguments.position,
        }
    }
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ExpectedResolve {
    name: String,
}

pub(super) fn resolve_problems(
    migration: &&MigrationState,
    expected: &ExpectedResolve,
) -> Vec<String> {
    let mut problems = Vec::new();
    let actual = ExpectedResolve {
        name: migration.name().to_string(),
    };
    if actual != *expected {
        problems.push(format!("expected {expected:?}, got {actual:?}"));
    }
    problems
}

impl From<&ResolveError> for ExpectedError {
    fn from(error: &ResolveError) -> Self {
        let kind = error.kind().to_string();
        match error.clone() {
            ResolveError::StatementNotResolvable {
                version,
                section,
                position,
            } => Self::Statement {
                kind,
                version,
                section: section.name().to_string(),
                position,
            },
        }
    }
}
