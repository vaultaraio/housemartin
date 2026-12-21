//! One migration of a source: its version, its name, its file name, its bytes and its checksum, and
//! the rules for its file name and its text.

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::num::NonZeroU64;

use super::checksum::Checksum;
use super::error::SourceError;

/// A migration's version: a positive whole number that puts the migration in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version(NonZeroU64);

impl Version {
    /// The version as a number. It is never 0.
    #[must_use]
    pub fn get(self) -> u64 {
        self.0.get()
    }
}

/// One migration file of a source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Migration {
    version: Version,
    name: String,
    file_name: String,
    bytes: Vec<u8>,
    checksum: Checksum,
}

impl Migration {
    /// The migration's version.
    #[must_use]
    pub fn version(&self) -> Version {
        self.version
    }

    /// The part of the file name between the first underscore and `.sql`.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The whole file name as given, such as `0007_add_trades_table.sql`.
    #[must_use]
    pub fn file_name(&self) -> &str {
        &self.file_name
    }

    /// The bytes of the file, unchanged.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The SHA-256 of the migration's text: the file read as UTF-8, with one byte-order mark at the
    /// start dropped and every CRLF and every lone CR made LF. Two files that differ only in their
    /// line endings have the same checksum.
    #[must_use]
    pub fn checksum(&self) -> Checksum {
        self.checksum
    }

    /// Reads one file whose name ends in `.sql` in any ASCII letter case.
    pub(crate) fn read(file_name: String, bytes: Vec<u8>) -> Result<Self, SourceError> {
        let bad_name = || SourceError::BadFileName {
            file: file_name.clone(),
        };
        let (digits, name) = file_name
            .strip_suffix(".sql")
            .and_then(|stem| stem.split_once('_'))
            .filter(|(digits, name)| is_version_digits(digits) && is_valid_name(name))
            .ok_or_else(bad_name)?;
        // Only ASCII digits get here, so the parse can fail only on a number too large.
        let value: u64 = digits.parse().map_err(|_| SourceError::VersionTooLarge {
            file: file_name.clone(),
        })?;
        let version =
            NonZeroU64::new(value)
                .map(Version)
                .ok_or_else(|| SourceError::VersionZero {
                    file: file_name.clone(),
                })?;
        let name = name.to_string();
        let text = decode_text(&bytes).map_err(|_| SourceError::MigrationNotUtf8 {
            file: file_name.clone(),
        })?;
        let checksum = Checksum::of(&text);
        Ok(Self {
            version,
            name,
            file_name,
            bytes,
            checksum,
        })
    }
}

/// The text of a migration, which its checksum covers.
fn decode_text(bytes: &[u8]) -> Result<String, core::str::Utf8Error> {
    let text = core::str::from_utf8(bytes)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    Ok(text.replace("\r\n", "\n").replace('\r', "\n"))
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
