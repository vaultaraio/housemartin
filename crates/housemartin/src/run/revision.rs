//! The ledger revision as a value, with its text form. An error of a run holds one, so the value
//! stands apart from the requests that read and check it, which are with the ledger.

/// The table identity and last checked sequence number from one status or history, or after the
/// outcome row of a failed statement.
/// `Display` and `FromStr` use the same `UUID:LAST` text as the command line.
/// Keep it with the statement and resolution until [`super::Runner::resolve`] records them.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LedgerRevision {
    pub(super) uuid: String,
    pub(super) last: u64,
}

impl std::fmt::Display for LedgerRevision {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "{}:{}", self.uuid, self.last)
    }
}

/// A revision needs both the table identity and the complete sequence number.
#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
#[error("use the nonzero ledger UUID and last sequence number from status as UUID:LAST")]
pub struct InvalidLedgerRevision;

impl std::str::FromStr for LedgerRevision {
    type Err = InvalidLedgerRevision;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let (uuid, sequence) = text.split_once(':').ok_or(InvalidLedgerRevision)?;
        if uuid.len() != 36
            || uuid == "00000000-0000-0000-0000-000000000000"
            || !uuid.bytes().enumerate().all(|(i, byte)| match i {
                8 | 13 | 18 | 23 => byte == b'-',
                _ => byte.is_ascii_hexdigit(),
            })
            || !sequence.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err(InvalidLedgerRevision);
        }
        let last = sequence.parse().map_err(|_| InvalidLedgerRevision)?;
        Ok(Self {
            uuid: uuid.to_ascii_lowercase(),
            last,
        })
    }
}
