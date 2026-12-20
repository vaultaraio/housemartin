//! The result that a case in `read/` or `statements/` expects: an accepted source or one error.
//! The probes expect the same errors. The list of every error kind is here too.

use housemartin_core::SourceError;
use serde::Deserialize;

/// Every error kind of the format. Each one needs at least one case.
pub(super) const KINDS: [&str; 26] = [
    "settings-not-toml",
    "unknown-setting",
    "setting-wrong-type",
    "unsupported-format",
    "unknown-numbering",
    "bad-ledger-database",
    "path-separator",
    "bad-settings-file-name",
    "bad-file-name",
    "version-zero",
    "version-too-large",
    "migration-not-utf8",
    "unclosed-string",
    "unclosed-quoted-name",
    "unclosed-block-comment",
    "unclosed-heredoc",
    "unexpected-character",
    "ambiguous-number-end",
    "insert-format-data",
    "escape-in-values",
    "statement-after-values",
    "semicolon-in-values",
    "quote-in-values",
    "string-followed-by-word",
    "duplicate-version",
    "version-gap",
];

/// The result a case expects: a source that the core accepts, shaped as `A`, or one error.
#[derive(Debug, Deserialize)]
pub(super) enum Expected<A> {
    #[serde(rename = "ok")]
    Accepted(A),
    #[serde(rename = "error")]
    Refused(ExpectedError),
}

/// The message of `SettingsNotToml` is not compared, so that variant has no details.
/// It is an empty struct variant on purpose: a unit variant would let extra fields through.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub(super) enum ExpectedError {
    SettingsNotToml {},
    UnknownSetting {
        key: String,
    },
    SettingWrongType {
        key: String,
        expected: String,
    },
    UnsupportedFormat {
        value: i64,
    },
    UnknownNumbering {
        value: String,
    },
    BadLedgerDatabase {
        value: String,
    },
    PathSeparator {
        file: String,
    },
    BadSettingsFileName {
        file: String,
    },
    BadFileName {
        file: String,
    },
    VersionZero {
        file: String,
    },
    VersionTooLarge {
        file: String,
    },
    MigrationNotUtf8 {
        file: String,
    },
    UnclosedString {
        file: String,
        line: usize,
    },
    UnclosedQuotedName {
        file: String,
        line: usize,
    },
    UnclosedBlockComment {
        file: String,
        line: usize,
    },
    UnclosedHeredoc {
        file: String,
        line: usize,
    },
    UnexpectedCharacter {
        file: String,
        line: usize,
        character: String,
    },
    AmbiguousNumberEnd {
        file: String,
        line: usize,
    },
    InsertFormatData {
        file: String,
        line: usize,
    },
    EscapeInValues {
        file: String,
        line: usize,
    },
    StatementAfterValues {
        file: String,
        line: usize,
    },
    SemicolonInValues {
        file: String,
        line: usize,
    },
    QuoteInValues {
        file: String,
        line: usize,
    },
    StringFollowedByWord {
        file: String,
        line: usize,
    },
    DuplicateVersion {
        version: u64,
        files: Vec<String>,
    },
    VersionGap {
        missing: u64,
    },
}

impl ExpectedError {
    pub(super) fn kind(&self) -> &'static str {
        match self {
            Self::SettingsNotToml {} => "settings-not-toml",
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

    /// Every detail that the message of this error must show to a reader.
    fn details(&self) -> Vec<String> {
        match self {
            Self::SettingsNotToml {} => Vec::new(),
            Self::UnknownSetting { key } => vec![key.clone()],
            Self::SettingWrongType { key, expected } => vec![key.clone(), expected.clone()],
            Self::UnsupportedFormat { value } => vec![value.to_string()],
            Self::UnknownNumbering { value } | Self::BadLedgerDatabase { value } => {
                vec![value.clone()]
            }
            Self::PathSeparator { file }
            | Self::BadSettingsFileName { file }
            | Self::BadFileName { file }
            | Self::VersionZero { file }
            | Self::VersionTooLarge { file }
            | Self::MigrationNotUtf8 { file } => vec![file.clone()],
            Self::UnclosedString { file, line }
            | Self::UnclosedQuotedName { file, line }
            | Self::UnclosedBlockComment { file, line }
            | Self::UnclosedHeredoc { file, line }
            | Self::AmbiguousNumberEnd { file, line }
            | Self::InsertFormatData { file, line }
            | Self::EscapeInValues { file, line }
            | Self::StatementAfterValues { file, line }
            | Self::SemicolonInValues { file, line }
            | Self::QuoteInValues { file, line }
            | Self::StringFollowedByWord { file, line } => vec![file.clone(), line.to_string()],
            Self::UnexpectedCharacter {
                file,
                line,
                character,
            } => vec![file.clone(), line.to_string(), character.clone()],
            Self::DuplicateVersion { version, files } => {
                let mut details = vec![version.to_string()];
                details.extend(files.iter().cloned());
                details
            }
            Self::VersionGap { missing } => vec![missing.to_string()],
        }
    }
}

impl From<&SourceError> for ExpectedError {
    fn from(error: &SourceError) -> Self {
        match error {
            SourceError::SettingsNotToml { .. } => Self::SettingsNotToml {},
            SourceError::UnknownSetting { key } => Self::UnknownSetting { key: key.clone() },
            SourceError::SettingWrongType { key, expected } => Self::SettingWrongType {
                key: (*key).to_string(),
                expected: (*expected).to_string(),
            },
            SourceError::UnsupportedFormat { value } => Self::UnsupportedFormat { value: *value },
            SourceError::UnknownNumbering { value } => Self::UnknownNumbering {
                value: value.clone(),
            },
            SourceError::BadLedgerDatabase { value } => Self::BadLedgerDatabase {
                value: value.clone(),
            },
            SourceError::PathSeparator { file } => Self::PathSeparator { file: file.clone() },
            SourceError::BadSettingsFileName { file } => {
                Self::BadSettingsFileName { file: file.clone() }
            }
            SourceError::BadFileName { file } => Self::BadFileName { file: file.clone() },
            SourceError::VersionZero { file } => Self::VersionZero { file: file.clone() },
            SourceError::VersionTooLarge { file } => Self::VersionTooLarge { file: file.clone() },
            SourceError::MigrationNotUtf8 { file } => Self::MigrationNotUtf8 { file: file.clone() },
            SourceError::UnclosedString { file, line } => Self::UnclosedString {
                file: file.clone(),
                line: *line,
            },
            SourceError::UnclosedQuotedName { file, line } => Self::UnclosedQuotedName {
                file: file.clone(),
                line: *line,
            },
            SourceError::UnclosedBlockComment { file, line } => Self::UnclosedBlockComment {
                file: file.clone(),
                line: *line,
            },
            SourceError::UnclosedHeredoc { file, line } => Self::UnclosedHeredoc {
                file: file.clone(),
                line: *line,
            },
            SourceError::UnexpectedCharacter {
                file,
                line,
                character,
            } => Self::UnexpectedCharacter {
                file: file.clone(),
                line: *line,
                character: format!("U+{:04X}", u32::from(*character)),
            },
            SourceError::AmbiguousNumberEnd { file, line } => Self::AmbiguousNumberEnd {
                file: file.clone(),
                line: *line,
            },
            SourceError::InsertFormatData { file, line } => Self::InsertFormatData {
                file: file.clone(),
                line: *line,
            },
            SourceError::EscapeInValues { file, line } => Self::EscapeInValues {
                file: file.clone(),
                line: *line,
            },
            SourceError::StatementAfterValues { file, line } => Self::StatementAfterValues {
                file: file.clone(),
                line: *line,
            },
            SourceError::SemicolonInValues { file, line } => Self::SemicolonInValues {
                file: file.clone(),
                line: *line,
            },
            SourceError::QuoteInValues { file, line } => Self::QuoteInValues {
                file: file.clone(),
                line: *line,
            },
            SourceError::StringFollowedByWord { file, line } => Self::StringFollowedByWord {
                file: file.clone(),
                line: *line,
            },
            SourceError::DuplicateVersion { version, files } => Self::DuplicateVersion {
                version: *version,
                files: files.clone(),
            },
            SourceError::VersionGap { missing } => Self::VersionGap { missing: *missing },
        }
    }
}

pub(super) fn refused_problems(error: &SourceError, expected: &ExpectedError) -> Vec<String> {
    let mut problems = Vec::new();
    let actual = ExpectedError::from(error);
    if actual != *expected {
        problems.push(format!("expected {expected:?}, got {actual:?}"));
    }
    if error.kind() != expected.kind() {
        problems.push(format!(
            "expected the kind {}, got {}",
            expected.kind(),
            error.kind()
        ));
    }
    let message = error.to_string();
    for detail in expected.details() {
        if !message.contains(&detail) {
            problems.push(format!("the message {message:?} does not show {detail:?}"));
        }
    }
    problems
}
