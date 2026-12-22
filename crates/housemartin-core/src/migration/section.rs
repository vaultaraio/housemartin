//! The two sections of a migration. Their names are written only here, so that the ledger and the
//! errors always use the same ones.

/// The up or the down part of a migration. The up sorts before the down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Section {
    /// The statements that make the change.
    Up,
    /// The statements that undo it.
    Down,
}

impl Section {
    const ALL: [Self; 2] = [Self::Up, Self::Down];

    /// The name that a row of the ledger and an error give the section.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Down => "down",
        }
    }

    /// The section with exactly this name. Letter case counts.
    pub(crate) fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|section| section.name() == name)
    }
}
