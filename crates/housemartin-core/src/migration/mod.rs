//! One migration of a source: its version, its name, its file name, its bytes, its checksum and
//! its statements.

mod checksum;
mod file;
mod splitter;

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use super::error::SourceError;
pub use checksum::Checksum;
pub use file::Version;
pub(crate) use file::is_sql_file;
pub use splitter::Statement;

/// One migration file of a source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Migration {
    version: Version,
    name: String,
    file_name: String,
    bytes: Vec<u8>,
    checksum: Checksum,
    statements: Vec<Statement>,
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

    /// The statements of the migration in the order they stand in the file. A migration may have
    /// none, for example when its text holds only white space and comments.
    #[must_use]
    pub fn statements(&self) -> &[Statement] {
        &self.statements
    }

    /// Reads one file whose name ends in `.sql` in any ASCII letter case.
    pub(crate) fn read(file_name: String, bytes: Vec<u8>) -> Result<Self, SourceError> {
        let (version, name) = file::read_file_name(&file_name)?;
        let name = name.to_string();
        let text = file::decode_text(&bytes).map_err(|_| SourceError::MigrationNotUtf8 {
            file: file_name.clone(),
        })?;
        let statements = splitter::split(&text).map_err(|problem| problem.in_file(&file_name))?;
        let checksum = Checksum::of(&text);
        Ok(Self {
            version,
            name,
            file_name,
            bytes,
            checksum,
            statements,
        })
    }
}
