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
    /// A string opened with `'` or `‘` is never closed.
    #[error(
        "migration file `{file}` has a string opened on line {line} that is never closed; add the closing quote"
    )]
    UnclosedString {
        /// The file name as given.
        file: String,
        /// The line of the opening quote.
        line: usize,
    },
    /// A name opened with a backtick, `"` or `“` is never closed.
    #[error(
        "migration file `{file}` has a quoted name opened on line {line} that is never closed; add the closing quote"
    )]
    UnclosedQuotedName {
        /// The file name as given.
        file: String,
        /// The line of the opening quote.
        line: usize,
    },
    /// A `/*` comment is never closed, counting the comments inside it.
    #[error(
        "migration file `{file}` has a `/*` comment opened on line {line} that is never closed; add `*/`, and one more `*/` for each `/*` inside it"
    )]
    UnclosedBlockComment {
        /// The file name as given.
        file: String,
        /// The line of the opening `/*`.
        line: usize,
    },
    /// An opening tag such as `$tag$` has no matching closing tag after it.
    #[error(
        "migration file `{file}` has a heredoc tag such as `$tag$` or `$$` on line {line} with no matching tag after it; repeat the tag exactly, letter case included, or remove the `$`"
    )]
    UnclosedHeredoc {
        /// The file name as given.
        file: String,
        /// The line of the opening tag.
        line: usize,
    },
    /// A character that ClickHouse cannot read stands outside a string, a quoted name, a comment
    /// and a heredoc.
    #[error(
        "migration file `{file}` has the character U+{:04X} on line {line}, which ClickHouse cannot read there; remove it or write it inside a string or a comment (a `#` starts a comment only before a space or `!`)",
        u32::from(*.character)
    )]
    UnexpectedCharacter {
        /// The file name as given.
        file: String,
        /// The line of the character.
        line: usize,
        /// The character itself.
        character: char,
    },
    /// A number is directly followed by `--` or by `$`, a number that starts with a `.` is directly
    /// followed by a letter, as in `.5VALUES`, or the sign after an exponent letter is not directly
    /// followed by a digit, as in `1e-a`.
    #[error(
        "migration file `{file}` has a number on line {line} that runs into what follows it, as in `1--2`, `1$a`, `.5a` or `1e-a`; write a space after the number"
    )]
    AmbiguousNumberEnd {
        /// The file name as given.
        file: String,
        /// The line where the number starts.
        line: usize,
    },
    /// An `INSERT` carries data after `FORMAT`, or calls `input`.
    #[error(
        "migration file `{file}` has data after the FORMAT of an INSERT, or a call to input, on line {line}; write the rows as INSERT ... VALUES or INSERT ... SELECT, and keep a comment or SETTINGS before FORMAT"
    )]
    InsertFormatData {
        /// The file name as given.
        file: String,
        /// The line of the data, of the call to `input`, or of a `FORMAT` that nothing follows.
        line: usize,
    },
    /// A `'` string in the data after `VALUES` holds `\x` without two hexadecimal digits after it.
    #[error(
        "migration file `{file}` has a string after VALUES on line {line} with `\\x` not followed by two hexadecimal digits; write two digits, as in `\\x41`, or write `\\\\x` for a backslash and an x"
    )]
    EscapeInValues {
        /// The file name as given.
        file: String,
        /// The line where the string starts.
        line: usize,
    },
    /// A statement follows an `INSERT` that holds data after `VALUES`.
    #[error(
        "migration file `{file}` has a statement on line {line} after an INSERT that holds data after VALUES; put the INSERT last, move what follows into the next migration, or write the insert as INSERT ... SELECT without the word VALUES"
    )]
    StatementAfterValues {
        /// The file name as given.
        file: String,
        /// The line of the first token of the statement that follows.
        line: usize,
    },
    /// A semicolon stands in the data after `VALUES` inside brackets, or inside a block comment that
    /// holds another `/*`.
    #[error(
        "migration file `{file}` has a semicolon in the data after VALUES on line {line}, inside brackets or inside a comment that holds another `/*`; close every bracket before the semicolon that ends the statement, write any other semicolon in a string with `'`, and put a comment that holds one before the INSERT"
    )]
    SemicolonInValues {
        /// The file name as given.
        file: String,
        /// The line where the comment, name, heredoc or string that holds the semicolon starts, or
        /// of the semicolon itself.
        line: usize,
    },
    /// A `'` stands in the data after `VALUES` inside a comment, a quoted name, a heredoc or a
    /// typographic string within brackets, or inside a block comment that holds another `/*`.
    #[error(
        "migration file `{file}` has a `'` in the data after VALUES on line {line}, inside a comment, a quoted name, a heredoc or a typographic string; write the text as a string with `'` and double each `'` in it, or put the comment before the INSERT"
    )]
    QuoteInValues {
        /// The file name as given.
        file: String,
        /// The line where the comment, name, heredoc or string starts.
        line: usize,
    },
    /// A `'` string in the data after `VALUES` is directly followed by a letter, a digit, `_` or
    /// `$`.
    #[error(
        "migration file `{file}` has a string after VALUES on line {line} that is directly followed by a letter, a digit, `_` or `$`; write each value as one string, as in '2020-01-01'"
    )]
    StringFollowedByWord {
        /// The file name as given.
        file: String,
        /// The line where the string starts.
        line: usize,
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
            Self::UnclosedString { .. } => "unclosed-string",
            Self::UnclosedQuotedName { .. } => "unclosed-quoted-name",
            Self::UnclosedBlockComment { .. } => "unclosed-block-comment",
            Self::UnclosedHeredoc { .. } => "unclosed-heredoc",
            Self::UnexpectedCharacter { .. } => "unexpected-character",
            Self::AmbiguousNumberEnd { .. } => "ambiguous-number-end",
            Self::InsertFormatData { .. } => "insert-format-data",
            Self::EscapeInValues { .. } => "escape-in-values",
            Self::StatementAfterValues { .. } => "statement-after-values",
            Self::SemicolonInValues { .. } => "semicolon-in-values",
            Self::QuoteInValues { .. } => "quote-in-values",
            Self::StringFollowedByWord { .. } => "string-followed-by-word",
            Self::DuplicateVersion { .. } => "duplicate-version",
            Self::VersionGap { .. } => "version-gap",
        }
    }
}
