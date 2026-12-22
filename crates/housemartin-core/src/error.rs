//! The ways reading a source can fail. Each has a stable kind name that every implementation shares.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// Why a source cannot be read.
///
/// The text of a message is for people and may change. [`SourceError::kind`] is the error's
/// stable name in the format, so a program that must tell errors apart matches on the variant, and
/// for [`SourceError::BadText`] on its `problem` too, or on the kind.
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
    /// The text of a migration breaks a rule of the format, and `problem` says which one.
    #[error("migration file `{file}` {}", .problem.message(*line))]
    BadText {
        /// The file name as given.
        file: String,
        /// The line that the problem is on, counted from 1. Each [`TextProblem`] says which line
        /// that is.
        line: usize,
        /// What is wrong there.
        problem: TextProblem,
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
            Self::BadText { problem, .. } => problem.kind(),
            Self::DuplicateVersion { .. } => "duplicate-version",
            Self::VersionGap { .. } => "version-gap",
        }
    }
}

/// The first words of a session statement, which acts on a session alone. The runner uses no
/// session, so the format refuses such a statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SessionStatementForm {
    /// The statement starts with `USE`.
    Use,
    /// The statement starts with `SET`, and not with `SET DEFAULT ROLE`.
    Set,
    /// The statement starts with `CREATE TEMPORARY` or with `CREATE OR REPLACE TEMPORARY`.
    CreateTemporary,
}

/// What is wrong in the text of a migration, and which line [`SourceError::BadText`] gives for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextProblem {
    /// A string opened with `'` or `‘` is never closed. The line is that of the opening quote.
    UnclosedString,
    /// A name opened with a backtick, `"` or `“` is never closed. The line is that of the opening
    /// quote.
    UnclosedQuotedName,
    /// A `/*` comment is never closed, counting the comments inside it. The line is that of the
    /// opening `/*`.
    UnclosedBlockComment,
    /// An opening tag such as `$tag$` has no matching closing tag after it. The line is that of the
    /// opening tag.
    UnclosedHeredoc,
    /// A character that ClickHouse cannot read stands outside a string, a quoted name, a comment
    /// and a heredoc. The line is that of the character.
    UnexpectedCharacter {
        /// The character itself.
        character: char,
    },
    /// A number is directly followed by `--` or by `$`, a number that starts with a `.` is directly
    /// followed by a letter, as in `.5VALUES`, or the sign after an exponent letter is not directly
    /// followed by a digit, as in `1e-a`. The line is where the number starts.
    AmbiguousNumberEnd,
    /// In a statement with the word `INSERT`, a later `FORMAT` is followed neither by `(` nor by a
    /// name and then the end of the statement. The line is that of the first character after the
    /// name that is not white space, of the token after `FORMAT` if it is not a name, or of
    /// `FORMAT` if the statement ends there.
    InsertFormatData,
    /// A statement follows an `INSERT` that holds data after `VALUES`, in the same section. The
    /// line is that of the first token of the statement that follows.
    StatementAfterValues,
    /// The data after `VALUES` holds a `;` other than the one that ends the statement: in a
    /// string, a quoted name, a comment or a heredoc, or as a semicolon token inside brackets. The
    /// line is where the comment, name, heredoc or string that holds the semicolon starts, or that
    /// of the semicolon itself.
    SemicolonInValues,
    /// A statement acts on a session alone, so it would do nothing for the statements after it.
    /// The line is that of the first token of the statement.
    SessionStatement {
        /// Which first words the statement has.
        form: SessionStatementForm,
    },
    /// A migration has no marker line, so its text does not say where the up ends or that there is
    /// no down. The line is the last one of the text, where a marker would be written.
    MissingMarker,
    /// A comment holds `housemartin:` but is not exactly a marker alone on its line. The line is
    /// where the comment starts.
    BadMarker,
    /// A migration has a second marker. The line is that of the second marker.
    DuplicateMarker,
    /// A marker stands inside a statement, which no semicolon has ended yet. The line is that of
    /// the marker.
    MarkerInStatement,
    /// No statement stands before the first marker. The line is that of the marker.
    EmptyUp,
    /// No statement follows `-- housemartin:down`. The line is that of the marker.
    EmptyDown,
    /// A statement follows `-- housemartin:irreversible`. The line is that of the first token of
    /// the statement.
    StatementAfterIrreversible,
    /// With `one_statement_per_migration`, the up or the down holds a second statement. The line is
    /// that of the first token of the second statement.
    SecondStatement,
}

impl TextProblem {
    fn kind(self) -> &'static str {
        match self {
            Self::UnclosedString => "unclosed-string",
            Self::UnclosedQuotedName => "unclosed-quoted-name",
            Self::UnclosedBlockComment => "unclosed-block-comment",
            Self::UnclosedHeredoc => "unclosed-heredoc",
            Self::UnexpectedCharacter { .. } => "unexpected-character",
            Self::AmbiguousNumberEnd => "ambiguous-number-end",
            Self::InsertFormatData => "insert-format-data",
            Self::StatementAfterValues => "statement-after-values",
            Self::SemicolonInValues => "semicolon-in-values",
            Self::SessionStatement { .. } => "session-statement",
            Self::MissingMarker => "missing-marker",
            Self::BadMarker => "bad-marker",
            Self::DuplicateMarker => "duplicate-marker",
            Self::MarkerInStatement => "marker-in-statement",
            Self::EmptyUp => "empty-up",
            Self::EmptyDown => "empty-down",
            Self::StatementAfterIrreversible => "statement-after-irreversible",
            Self::SecondStatement => "second-statement",
        }
    }

    /// What the message of the error says after the name of the file.
    fn message(self, line: usize) -> String {
        match self {
            Self::UnclosedString => format!(
                "has a string opened on line {line} that is never closed; add the closing quote"
            ),
            Self::UnclosedQuotedName => format!(
                "has a quoted name opened on line {line} that is never closed; add the closing quote"
            ),
            Self::UnclosedBlockComment => format!(
                "has a `/*` comment opened on line {line} that is never closed; add `*/`, and one more `*/` for each `/*` inside it"
            ),
            Self::UnclosedHeredoc => format!(
                "has a heredoc tag such as `$tag$` or `$$` on line {line} with no matching tag after it; repeat the tag exactly, letter case included, or remove the `$`"
            ),
            Self::UnexpectedCharacter { character } => format!(
                "has the character U+{:04X} on line {line}, which ClickHouse cannot read there; remove it or write it inside a string or a comment (a `#` starts a comment only before a space or `!`)",
                u32::from(character)
            ),
            Self::AmbiguousNumberEnd => format!(
                "has a number on line {line} that runs into what follows it, as in `1--2`, `1$a`, `.5a` or `1e-a`; write a space after the number"
            ),
            Self::InsertFormatData => format!(
                "has a FORMAT in a statement with INSERT that is followed by no format name, or by a format name and then more text, on line {line}; write the rows as INSERT ... VALUES or INSERT ... SELECT, put a comment or SETTINGS before FORMAT, and write a column or a table named format in backticks"
            ),
            Self::StatementAfterValues => format!(
                "has a statement on line {line} after an INSERT that holds data after VALUES; put the INSERT last in its section, move what follows into the next migration, or write the insert as INSERT ... SELECT without the word VALUES"
            ),
            Self::SemicolonInValues => format!(
                "has a semicolon in the data after VALUES on line {line} that does not end the statement; write a semicolon inside a value as `\\x3B` in a string with `'`, put a comment that holds one before the INSERT, and close every bracket before the semicolon that ends the statement"
            ),
            Self::SessionStatement { form } => {
                let (statement, instead) = match form {
                    SessionStatementForm::Use => (
                        "a USE statement",
                        "name each table with its database, as in `db.trades`",
                    ),
                    SessionStatementForm::Set => (
                        "a SET statement",
                        "put a setting in a SETTINGS clause on the statement that needs it; of the statements that start with SET, only SET DEFAULT ROLE is allowed",
                    ),
                    SessionStatementForm::CreateTemporary => (
                        "a CREATE TEMPORARY statement",
                        "make a plain table in place of the temporary one, and drop it when it is no longer needed",
                    ),
                };
                format!(
                    "has {statement} on line {line}, which would do nothing for the statements after it, because each statement is sent in a request of its own with no session; {instead}"
                )
            }
            Self::MissingMarker => format!(
                "ends on line {line} without a marker; after the semicolon of the last up statement, add the line `-- housemartin:down` and the statements that undo the up, or the line `-- housemartin:irreversible`"
            ),
            Self::BadMarker => format!(
                "has a comment that starts on line {line} and holds `housemartin:` but is not a marker; write exactly `-- housemartin:down` or `-- housemartin:irreversible`, alone on its line, or leave `housemartin:` out of the comment"
            ),
            Self::DuplicateMarker => format!(
                "has a second marker on line {line}; keep one `-- housemartin:down` or one `-- housemartin:irreversible`"
            ),
            Self::MarkerInStatement => format!(
                "has a marker on line {line} inside a statement; end the statement before it with a semicolon"
            ),
            Self::EmptyUp => format!(
                "has no statement before the marker on line {line}; write the statements of the up before it"
            ),
            Self::EmptyDown => format!(
                "has no statement after the marker on line {line}; write the statements that undo the up after it, or use `-- housemartin:irreversible`"
            ),
            Self::StatementAfterIrreversible => format!(
                "has a statement on line {line} after `-- housemartin:irreversible`; move it before the marker, or write `-- housemartin:down` if it undoes the up"
            ),
            Self::SecondStatement => format!(
                "has a second statement in one section on line {line}, and `one_statement_per_migration` is true in housemartin.toml; move it into a migration of its own"
            ),
        }
    }
}
