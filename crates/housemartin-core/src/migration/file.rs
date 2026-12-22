//! The rules for the file of a migration: its name, which holds the version and the name of the
//! migration, and its bytes, which hold the text.

use alloc::string::{String, ToString};
use core::num::NonZeroU64;

use crate::error::SourceError;

/// A migration's version: a positive whole number that puts the migration in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version(NonZeroU64);

impl Version {
    /// A number as a version. `None` for 0, which no migration has.
    pub(crate) fn new(value: u64) -> Option<Self> {
        NonZeroU64::new(value).map(Self)
    }

    /// The version as a number. It is never 0.
    #[must_use]
    pub fn get(self) -> u64 {
        self.0.get()
    }
}

/// Whether a file is a migration. The suffix `.sql` is compared without regard to ASCII letter
/// case, so that a name such as `0002_b.SQL` is refused as a bad name and never skipped without
/// a message.
pub(crate) fn is_sql_file(file_name: &str) -> bool {
    // Compare bytes, never slice the text: a character may end inside the last four bytes.
    file_name
        .as_bytes()
        .last_chunk::<4>()
        .is_some_and(|suffix| suffix.eq_ignore_ascii_case(b".sql"))
}

/// Reads the version and the name from a file name, which must end in `.sql` in lowercase.
pub(super) fn read_file_name(file_name: &str) -> Result<(Version, &str), SourceError> {
    let bad_name = || SourceError::BadFileName {
        file: file_name.to_string(),
    };
    let (digits, name) = file_name
        .strip_suffix(".sql")
        .and_then(|stem| stem.split_once('_'))
        .filter(|(digits, name)| is_version_digits(digits) && is_valid_name(name))
        .ok_or_else(bad_name)?;
    // Only ASCII digits get here, so the parse can fail only on a number too large.
    let value: u64 = digits.parse().map_err(|_| SourceError::VersionTooLarge {
        file: file_name.to_string(),
    })?;
    let version = Version::new(value).ok_or_else(|| SourceError::VersionZero {
        file: file_name.to_string(),
    })?;
    Ok((version, name))
}

fn is_version_digits(digits: &str) -> bool {
    !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
}

fn is_valid_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|first| first.is_ascii_lowercase() || first.is_ascii_digit())
        && bytes.all(|rest| rest.is_ascii_lowercase() || rest.is_ascii_digit() || rest == b'_')
}

/// The text of a migration, which its checksum covers.
pub(super) fn decode_text(bytes: &[u8]) -> Result<String, core::str::Utf8Error> {
    let text = core::str::from_utf8(bytes)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    Ok(text.replace("\r\n", "\n").replace('\r', "\n"))
}
