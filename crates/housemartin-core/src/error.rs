//! The ways reading a source can fail. Each has a stable kind name that every implementation shares.

use alloc::string::String;
use alloc::vec::Vec;

/// Why a source cannot be read.
///
/// The text of a message is for people and may change. [`SourceError::kind`] is the error's
/// stable name in the format, so a program that must tell errors apart matches on the variant or
/// on the kind.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SourceError {
    /// `housemartin.toml` is not UTF-8 text, or it is not valid TOML.
    #[error("housemartin.toml is not valid TOML: {message}")]
    SettingsNotToml {
        /// What the reader found wrong, as text.
        message: String,
    },
    /// `housemartin.toml` holds a key that is not a setting.
    #[error(
        "unknown setting `{key}` in housemartin.toml; the settings are format, numbering, one_statement_per_migration and ledger_database"
    )]
    UnknownSetting {
        /// The first unknown key, in byte order.
        key: String,
    },
    /// A setting holds a value of the wrong TOML type.
    #[error("setting `{key}` in housemartin.toml has the wrong type: expected {expected}")]
    SettingWrongType {
        /// The key of the setting, such as `format`.
        key: &'static str,
        /// The TOML type the setting needs: `integer`, `string` or `boolean`.
        expected: &'static str,
    },
    /// The `format` setting names a format version that this implementation does not know.
    #[error("setting `format` in housemartin.toml is {value}, but only format 1 is supported")]
    UnsupportedFormat {
        /// The number in the file.
        value: i64,
    },
    /// The `numbering` setting is neither `counter` nor `timestamp`.
    #[error(
        "setting `numbering` in housemartin.toml is \"{value}\"; use \"counter\" or \"timestamp\", in lowercase"
    )]
    UnknownNumbering {
        /// The text in the file.
        value: String,
    },
    /// The `ledger_database` setting is not a valid database name.
    #[error(
        "setting `ledger_database` in housemartin.toml is \"{value}\"; use letters, digits and underscores, and do not start with a digit"
    )]
    BadLedgerDatabase {
        /// The text in the file.
        value: String,
    },
    /// A file name holds `/` or `\`, as the name of a file in a subfolder does.
    #[error(
        "file `{file}` has a path separator in its name; keep every file of a source directly in the source folder"
    )]
    PathSeparator {
        /// The file name as given.
        file: String,
    },
    /// A file name is `housemartin.toml` in other ASCII letter case, such as `Housemartin.toml`.
    #[error(
        "file `{file}` differs from `housemartin.toml` only in letter case, and only that exact name holds the settings; rename it to exactly `housemartin.toml`"
    )]
    BadSettingsFileName {
        /// The file name as given.
        file: String,
    },
    /// A file name ends in `.sql` but is not a valid migration name.
    #[error(
        "migration file `{file}` has an invalid name; use digits, an underscore, a name of lowercase letters, digits and underscores that starts with a letter or a digit, then `.sql`, as in `0007_add_trades_table.sql`"
    )]
    BadFileName {
        /// The file name as given.
        file: String,
    },
    /// A migration's version is 0.
    #[error("migration file `{file}` has version 0; versions start at 1")]
    VersionZero {
        /// The file name as given.
        file: String,
    },
    /// A migration's version does not fit in 64 bits.
    #[error(
        "migration file `{file}` has a version above 18446744073709551615, which is the largest that fits in 64 bits"
    )]
    VersionTooLarge {
        /// The file name as given.
        file: String,
    },
    /// A migration file is not UTF-8 text.
    #[error("migration file `{file}` is not UTF-8 text; save it as UTF-8")]
    MigrationNotUtf8 {
        /// The file name as given.
        file: String,
    },
    /// Two or more migration files have the same version.
    #[error("version {version} is used by more than one migration file: {}", .files.join(", "))]
    DuplicateVersion {
        /// The version that more than one file uses.
        version: u64,
        /// Every file with that version, in byte order of the name.
        files: Vec<String>,
    },
    /// With counter numbering, a version is missing between 1 and the highest.
    #[error(
        "version {missing} is missing; counter numbering needs versions 1 to n with no gap, and `numbering = \"timestamp\"` in housemartin.toml allows gaps"
    )]
    VersionGap {
        /// The lowest version from 1 upward that no migration has.
        missing: u64,
    },
}

impl SourceError {
    /// The stable kind name of this error in the format, such as `duplicate-version`.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::SettingsNotToml { .. } => "settings-not-toml",
            Self::UnknownSetting { .. } => "unknown-setting",
            Self::SettingWrongType { .. } => "setting-wrong-type",
            Self::UnsupportedFormat { .. } => "unsupported-format",
            Self::UnknownNumbering { .. } => "unknown-numbering",
            Self::BadLedgerDatabase { .. } => "bad-ledger-database",
            Self::PathSeparator { .. } => "path-separator",
            Self::BadSettingsFileName { .. } => "bad-settings-file-name",
            Self::BadFileName { .. } => "bad-file-name",
            Self::VersionZero { .. } => "version-zero",
            Self::VersionTooLarge { .. } => "version-too-large",
            Self::MigrationNotUtf8 { .. } => "migration-not-utf8",
            Self::DuplicateVersion { .. } => "duplicate-version",
            Self::VersionGap { .. } => "version-gap",
        }
    }
}
