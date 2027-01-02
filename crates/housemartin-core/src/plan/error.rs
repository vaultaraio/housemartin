//! The ways a command can be refused before anything is sent. Each has a stable kind name that
//! every implementation shares.

use alloc::string::String;

use crate::migration::Section;

/// Why there is no plan for an up, a down, an adopt or a rebuild.
///
/// The text of a message is for people and may change. [`PlanError::kind`] is the error's stable
/// name in the format.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlanError {
    /// Nothing proves whether a statement in the ledger ran.
    #[error(
        "statement {position} of the {} of migration {version} is waiting for a person; check on the target whether it ran, then record that with resolve, which takes version {version}, section {} and position {position}",
        .section.name(), .section.name()
    )]
    StatementWaitingForAPerson {
        /// The version of the migration.
        version: u64,
        /// The section of the statement.
        section: Section,
        /// The place of the statement in its section.
        position: u32,
    },
    /// An up or an adopt was asked for while a down stopped partway.
    #[error(
        "migration {version} is partly reverted, so no up or adopt can run; finish it with down, or resolve its statements"
    )]
    MigrationPartlyReverted {
        /// The version of the migration.
        version: u64,
    },
    /// A down, an adopt or a rebuild was asked for while an up stopped partway.
    #[error(
        "migration {version} is partly applied, so no down can run and it cannot be adopted; finish it with up, or resolve its statements"
    )]
    MigrationPartlyApplied {
        /// The version of the migration.
        version: u64,
    },
    /// `up --to` or `adopt --to` names a version that the source does not hold.
    #[error(
        "the source holds no migration with version {version}; give --to a version that the source holds"
    )]
    VersionNotInSource {
        /// The version that was given.
        version: u64,
    },
    /// `down --to` names a version other than 0 that is not applied.
    #[error(
        "no applied migration has version {version}; give down --to the version of an applied migration, or 0 to revert every one"
    )]
    VersionNotApplied {
        /// The version that was given.
        version: u64,
    },
    /// `down` asks for more migrations than are applied.
    #[error(
        "the number of migrations to revert is {count} and the number applied is {applied}; a down reverts only applied migrations"
    )]
    DownCountTooLarge {
        /// The number of migrations that was asked for.
        count: u64,
        /// The number of migrations that are applied.
        applied: u64,
    },
    /// The file of an applied migration was edited.
    #[error(
        "{file} is not the file that migration {version} was applied with; put the file back as it was applied, or revert the migration first"
    )]
    AppliedMigrationChanged {
        /// The version of the migration.
        version: u64,
        /// The name of its file in the source.
        file: String,
    },
    /// The source lost the file of an applied migration, and holds a higher version.
    #[error(
        "migration {version}, `{name}`, is applied and has no file in the source; put the file back, or revert the migration"
    )]
    AppliedMigrationMissing {
        /// The version of the migration.
        version: u64,
        /// Its name in the ledger.
        name: String,
    },
    /// A pending migration would be applied out of order.
    #[error(
        "{file} is pending at version {version}, below version {highest_applied}, which is applied or partly applied. Use a source that matches the target and number new migrations above {highest_applied}"
    )]
    PendingBelowApplied {
        /// The version of the pending migration.
        version: u64,
        /// The name of its file in the source.
        file: String,
        /// This is the highest applied or partly applied version in the ledger.
        highest_applied: u64,
    },
    /// A statement that already ran is not in the source as it was sent.
    #[error(
        "statement {position} of the up of migration {version} is done, and the source no longer holds it as it was sent; put it back, or undo it by hand on the target and resolve it as not run"
    )]
    DoneStatementChanged {
        /// The version of the migration.
        version: u64,
        /// The place of the statement in the up.
        position: u32,
    },
    /// The down would have to revert a migration that has no down.
    #[error(
        "migration {version} is irreversible, so no down can pass it; revert only the migrations above version {version}"
    )]
    IrreversibleMigration {
        /// The version of the migration.
        version: u64,
    },
    /// A rebuild was asked for on a target that is not marked disposable.
    #[error(
        "the target is protected, so no rebuild can run; if its data may be destroyed, mark it with `mark disposable` on the command line or `Runner::mark` in a program"
    )]
    TargetProtected,
}

impl PlanError {
    /// The error's stable kind name, such as `down-count-too-large`.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::StatementWaitingForAPerson { .. } => "statement-waiting-for-a-person",
            Self::MigrationPartlyReverted { .. } => "migration-partly-reverted",
            Self::MigrationPartlyApplied { .. } => "migration-partly-applied",
            Self::VersionNotInSource { .. } => "version-not-in-source",
            Self::VersionNotApplied { .. } => "version-not-applied",
            Self::DownCountTooLarge { .. } => "down-count-too-large",
            Self::AppliedMigrationChanged { .. } => "applied-migration-changed",
            Self::AppliedMigrationMissing { .. } => "applied-migration-missing",
            Self::PendingBelowApplied { .. } => "pending-below-applied",
            Self::DoneStatementChanged { .. } => "done-statement-changed",
            Self::IrreversibleMigration { .. } => "irreversible-migration",
            Self::TargetProtected => "target-protected",
        }
    }
}
