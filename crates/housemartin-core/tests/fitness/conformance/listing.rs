//! What a case in `listing/` holds: every migration of a source and a ledger, with its state and
//! its reasons. Also how the core's listing is compared with it, and with the plan of an up.

use housemartin_core::{
    LedgerState, ListedMigration, Listing, Plan, PlanError, Section, Source, UpCommand,
};
use serde::Deserialize;

use super::error::ExpectedError;

/// The file `expected.json` of a case. A listing never fails, so there is no `ok` or `error`.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ExpectedListing {
    migrations: Vec<ExpectedListed>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpectedListed {
    version: u64,
    name: String,
    // Without this attribute a case that leaves the key out reads as `null`.
    #[serde(deserialize_with = "Option::deserialize")]
    file: Option<String>,
    state: String,
    reasons: Vec<ExpectedError>,
    ahead: bool,
}

impl From<&ListedMigration> for ExpectedListed {
    fn from(migration: &ListedMigration) -> Self {
        Self {
            version: migration.version().get(),
            name: migration.name().to_string(),
            file: migration.file_name().map(str::to_string),
            state: migration.state().name().to_string(),
            reasons: migration
                .reasons()
                .iter()
                .map(ExpectedError::from)
                .collect(),
            ahead: migration.is_ahead(),
        }
    }
}

pub(super) fn listing_problems(listing: &Listing, expected: &ExpectedListing) -> Vec<String> {
    let mut problems = Vec::new();
    let actual = ExpectedListing {
        migrations: listing
            .migrations()
            .iter()
            .map(ExpectedListed::from)
            .collect(),
    };
    if actual != *expected {
        problems.push(format!("expected {expected:?}, got {actual:?}"));
    }
    problems
}

/// What is wrong between the plan of an up of everything and the listing of the same source and
/// ledger. The plan must be refused exactly when the listing holds a reason, with the reason that
/// comes first in the order of the checks of a plan.
pub(super) fn plan_problems(source: &Source, ledger: &LedgerState) -> Vec<String> {
    let listing = Listing::of(source, ledger);
    let first = listing
        .migrations()
        .iter()
        .flat_map(ListedMigration::reasons)
        .min_by_key(|reason| place_in_the_checks(reason));
    let plan = Plan::up(source, ledger, UpCommand::All);
    let mut problems = Vec::new();
    if plan.as_ref().err() != first {
        problems.push(format!(
            "the plan of an up gives {:?}, and the first reason of the listing is {first:?}",
            plan.as_ref().err()
        ));
    }
    if let Ok(plan) = plan {
        let ahead: Vec<_> = listing
            .migrations()
            .iter()
            .filter(|migration| migration.is_ahead())
            .map(ListedMigration::version)
            .collect();
        if plan.ahead() != ahead {
            problems.push(format!(
                "the plan says ahead {:?}, and the listing {ahead:?}",
                plan.ahead()
            ));
        }
    }
    problems
}

/// Where a reason stands in the order of the checks of a plan in the format document: a waiting
/// statement of any migration, then a partly reverted migration, then one pass over the versions.
/// It is worked out from the reason itself, never from its place in the listing.
fn place_in_the_checks(reason: &PlanError) -> (u8, u64, u8, u32) {
    match *reason {
        PlanError::StatementWaitingForAPerson {
            version,
            section,
            position,
        } => {
            let section = match section {
                Section::Up => 0,
                Section::Down => 1,
            };
            (1, version, section, position)
        }
        PlanError::MigrationPartlyReverted { version } => (2, version, 0, 0),
        PlanError::AppliedMigrationChanged { version, .. } => (4, version, 1, 0),
        PlanError::AppliedMigrationMissing { version, .. } => (4, version, 2, 0),
        PlanError::PendingBelowApplied { version, .. } => (4, version, 3, 0),
        PlanError::DoneStatementChanged { version, .. } => (4, version, 4, 0),
        _ => panic!("a listing holds no reason {reason:?}"),
    }
}
