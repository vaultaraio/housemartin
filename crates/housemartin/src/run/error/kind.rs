//! The stable kind name of each error of the runner.

use super::RunError;

impl RunError {
    /// The error's stable kind name, such as `locked`. An error of the ledger, of the plan or of a
    /// resolve has the kind that the core gives it. A bad name of the ledger's database has the kind
    /// that the core gives the same fault in the settings file.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::BadLedgerDatabase { .. } => "bad-ledger-database",
            Self::ServerNotAnswering { .. } => "server-not-answering",
            Self::ClusterNotNamed { .. } => "cluster-not-named",
            Self::ClusterDiffers { .. } => "cluster-differs",
            Self::ClusterNotWhole { .. } => "cluster-not-whole",
            Self::RequestFailed { .. } => "request-failed",
            Self::DatabaseDiffers { .. } => "database-differs",
            Self::LedgerNotBound { .. } => "ledger-not-bound",
            Self::Locked { .. } => "locked",
            Self::NotLocked { .. } => "not-locked",
            Self::LockDiffers { .. } => "lock-differs",
            Self::UnlockNotRecorded { .. } => "unlock-not-recorded",
            Self::LockNotReleased { .. } => "lock-not-released",
            Self::Ledger(error) => error.kind(),
            Self::Plan(error) => error.kind(),
            Self::DownChanged => "down-changed",
            Self::LedgerChanged => "ledger-changed",
            Self::DownInterrupted { error, .. } => error.kind(),
            Self::LedgerNotIdentified { .. } => "ledger-not-identified",
            Self::Resolve(error) => error.kind(),
            Self::StatementNotParsed { .. } => "statement-not-parsed",
            Self::StatementFailed { .. } => "statement-failed",
            Self::OutcomeNotWritten { .. } => "outcome-not-written",
            Self::LockLost { .. } => "lock-lost",
        }
    }
}
