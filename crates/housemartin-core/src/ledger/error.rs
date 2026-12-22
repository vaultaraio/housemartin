//! The ways reading a ledger can fail. Each has a stable kind name that every implementation shares.

use alloc::string::String;

/// Why a ledger cannot be read. A person repairs the ledger, or uses a newer build, before any
/// command runs again.
///
/// The text of a message is for people and may change. [`LedgerError::kind`] is the error's
/// stable name in the format.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LedgerError {
    /// The sequence numbers do not count up from 1 with none left out: a row was deleted, or a
    /// row has a number that it should not have.
    #[error(
        "the row that should have sequence number {missing} was deleted or has another number; repair the ledger with SQL before any command runs again"
    )]
    SequenceNumberGap {
        /// The number that was expected at the first place where the count breaks.
        missing: u64,
    },
    /// Two or more rows have the same sequence number.
    #[error(
        "more than one row of the ledger has sequence number {sequence_number}, as two runs at one time can leave it; repair the ledger with SQL before any command runs again"
    )]
    DuplicateSequenceNumber {
        /// The number that occurs more than once.
        sequence_number: u64,
    },
    /// A row was written under a format version that this build does not know.
    #[error(
        "the row with sequence number {sequence_number} was written under format version {value}, which this build does not know; a newer build may have written it, so use a build that knows that version"
    )]
    UnknownRowFormat {
        /// The sequence number of the row.
        sequence_number: u64,
        /// The format version that the row holds.
        value: u16,
    },
    /// A row has a kind that this build does not know.
    #[error(
        "the row with sequence number {sequence_number} has the kind `{value}`, which this build does not know; a newer build may have written it, so use a build that knows that kind"
    )]
    UnknownRowKind {
        /// The sequence number of the row.
        sequence_number: u64,
        /// The kind that the row holds.
        value: String,
    },
    /// A column that the kind of a row uses holds what the format does not allow.
    #[error(
        "the row with sequence number {sequence_number} does not fit its kind; compare its columns with what the format document asks of that kind, then repair the row with SQL"
    )]
    BadRow {
        /// The sequence number of the row.
        sequence_number: u64,
    },
}

impl LedgerError {
    /// The error's stable kind name, such as `sequence-number-gap`.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::SequenceNumberGap { .. } => "sequence-number-gap",
            Self::DuplicateSequenceNumber { .. } => "duplicate-sequence-number",
            Self::UnknownRowFormat { .. } => "unknown-row-format",
            Self::UnknownRowKind { .. } => "unknown-row-kind",
            Self::BadRow { .. } => "bad-row",
        }
    }
}
