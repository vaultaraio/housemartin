//! The eleven kinds of row. Their names are written only here, so that reading a ledger and
//! writing a row always use the same ones.

/// What a row of the ledger records. The column `kind` holds [`RowKind::name`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RowKind {
    /// A statement is about to be sent.
    Started,
    /// The server answered a statement with no error.
    Finished,
    /// A statement failed, and it is proven that it never started.
    Refused,
    /// A statement failed, and nothing proves that it did not run.
    Unknown,
    /// A person said whether a statement ran.
    Resolved,
    /// Every statement of the up of a migration finished.
    Applied,
    /// Every statement of the stored down of a migration finished.
    Reverted,
    /// A migration was recorded as applied without running it.
    Adopted,
    /// A person cleared the lock.
    Unlocked,
    /// A person marked the target as disposable.
    Disposable,
    /// A person marked the target as protected.
    Protected,
}

impl RowKind {
    const ALL: [Self; 11] = [
        Self::Started,
        Self::Finished,
        Self::Refused,
        Self::Unknown,
        Self::Resolved,
        Self::Applied,
        Self::Reverted,
        Self::Adopted,
        Self::Unlocked,
        Self::Disposable,
        Self::Protected,
    ];

    /// The name that the column `kind` holds.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Started => "started",
            Self::Finished => "finished",
            Self::Refused => "refused",
            Self::Unknown => "unknown",
            Self::Resolved => "resolved",
            Self::Applied => "applied",
            Self::Reverted => "reverted",
            Self::Adopted => "adopted",
            Self::Unlocked => "unlocked",
            Self::Disposable => "disposable",
            Self::Protected => "protected",
        }
    }

    /// The kind with exactly this name. Letter case counts.
    pub(super) fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }
}
