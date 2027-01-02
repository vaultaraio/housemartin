//! What a case in `plan/` holds: a command and the plan it gives. Also how the core's plan is
//! compared with it, and how the core's error becomes the error that a case expects.

use std::num::NonZeroU64;

use housemartin_core::{ClosingRow, DownCommand, Plan, PlanError, PlannedMigration, UpCommand};
use serde::{Deserialize, Deserializer};

use super::error::ExpectedError;

/// The file `command.json` of a case: one key, which names the command.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum CommandFile {
    Up(UpArguments),
    Down(DownArguments),
    Adopt(AdoptArguments),
    Rebuild(RebuildArguments),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RebuildArguments {}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AdoptArguments {
    pub(super) to: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct UpArguments {
    #[serde(default, deserialize_with = "number_when_present")]
    to: Option<u64>,
}

/// Reads a key that may be absent, and refuses `null` where the key is present.
fn number_when_present<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<u64>, D::Error> {
    u64::deserialize(deserializer).map(Some)
}

impl UpArguments {
    pub(super) fn command(&self) -> UpCommand {
        self.to.map_or(UpCommand::All, UpCommand::To)
    }
}

/// A down has exactly one argument.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum DownArguments {
    Count(NonZeroU64),
    To(u64),
}

impl DownArguments {
    pub(super) fn command(&self) -> DownCommand {
        match *self {
            Self::Count(count) => DownCommand::Count(count),
            Self::To(version) => DownCommand::To(version),
        }
    }
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ExpectedUpPlan {
    migrations: Vec<ExpectedMigration>,
    ahead: Vec<u64>,
}

/// The plan of a down has no key `ahead`.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ExpectedDownPlan {
    migrations: Vec<ExpectedMigration>,
}

/// A rebuild has two plans, that of a down and that of an up.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ExpectedRebuild {
    down: ExpectedDownPlan,
    up: ExpectedUpPlan,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpectedMigration {
    version: u64,
    name: String,
    statements: Vec<ExpectedStatement>,
    closing_row: ExpectedClosingRow,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpectedStatement {
    position: u32,
    text: String,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum ExpectedClosingRow {
    Applied { checksum: String, down: Vec<String> },
    Adopted { checksum: String, down: Vec<String> },
    // The braces make serde refuse a key too many, which it lets pass for a variant without them.
    Reverted {},
}

impl From<&PlannedMigration> for ExpectedMigration {
    fn from(migration: &PlannedMigration) -> Self {
        Self {
            version: migration.version().get(),
            name: migration.name().to_string(),
            statements: migration
                .statements()
                .iter()
                .map(|statement| ExpectedStatement {
                    position: statement.position(),
                    text: statement.text().to_string(),
                })
                .collect(),
            closing_row: match migration.closing_row() {
                ClosingRow::Applied { checksum, down } => ExpectedClosingRow::Applied {
                    checksum: checksum.to_string(),
                    down: down.clone(),
                },
                ClosingRow::Adopted { checksum, down } => ExpectedClosingRow::Adopted {
                    checksum: checksum.to_string(),
                    down: down.clone(),
                },
                ClosingRow::Reverted => ExpectedClosingRow::Reverted {},
            },
        }
    }
}

fn migrations_of(plan: &Plan) -> Vec<ExpectedMigration> {
    plan.migrations()
        .iter()
        .map(ExpectedMigration::from)
        .collect()
}

pub(super) fn up_problems(plan: &Plan, expected: &ExpectedUpPlan) -> Vec<String> {
    let mut problems = Vec::new();
    let actual = ExpectedUpPlan {
        migrations: migrations_of(plan),
        ahead: plan.ahead().iter().map(|version| version.get()).collect(),
    };
    if actual != *expected {
        problems.push(format!("expected {expected:?}, got {actual:?}"));
    }
    problems
}

pub(super) fn down_problems(plan: &Plan, expected: &ExpectedDownPlan) -> Vec<String> {
    let mut problems = Vec::new();
    let actual = ExpectedDownPlan {
        migrations: migrations_of(plan),
    };
    if actual != *expected {
        problems.push(format!("expected {expected:?}, got {actual:?}"));
    }
    if !plan.ahead().is_empty() {
        problems.push(format!(
            "the plan of a down holds no version that is ahead, got {:?}",
            plan.ahead()
        ));
    }
    problems
}

pub(super) fn rebuild_problems(plans: &(Plan, Plan), expected: &ExpectedRebuild) -> Vec<String> {
    let (down, up) = plans;
    let mut problems = down_problems(down, &expected.down);
    problems.extend(up_problems(up, &expected.up));
    problems
}

impl From<&PlanError> for ExpectedError {
    fn from(error: &PlanError) -> Self {
        let kind = error.kind().to_string();
        match error.clone() {
            PlanError::TargetProtected => Self::NoDetails { kind },
            PlanError::StatementWaitingForAPerson {
                version,
                section,
                position,
            } => Self::Statement {
                kind,
                version,
                section: section.name().to_string(),
                position,
            },
            PlanError::MigrationPartlyReverted { version }
            | PlanError::MigrationPartlyApplied { version }
            | PlanError::VersionNotInSource { version }
            | PlanError::VersionNotApplied { version }
            | PlanError::IrreversibleMigration { version } => Self::Version { kind, version },
            PlanError::DownCountTooLarge { count, applied } => Self::Count {
                kind,
                count,
                applied,
            },
            PlanError::AppliedMigrationChanged { version, file } => Self::VersionFile {
                kind,
                version,
                file,
            },
            PlanError::AppliedMigrationMissing { version, name } => Self::VersionName {
                kind,
                version,
                name,
            },
            PlanError::PendingBelowApplied {
                version,
                file,
                highest_applied,
            } => Self::BelowApplied {
                kind,
                version,
                file,
                highest_applied,
            },
            PlanError::DoneStatementChanged { version, position } => Self::VersionPosition {
                kind,
                version,
                position,
            },
        }
    }
}
