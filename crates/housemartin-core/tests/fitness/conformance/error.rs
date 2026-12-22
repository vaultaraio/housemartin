//! The errors that a case or a probe expects, with the details of each, and the list of every
//! error kind of the format.

use housemartin_core::{LedgerError, SourceError, TextProblem};
use serde::Deserialize;

/// Every error kind of the format. Each one needs at least one case.
pub(super) const KINDS: [&str; 36] = [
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
    "statement-after-values",
    "semicolon-in-values",
    "missing-marker",
    "bad-marker",
    "duplicate-marker",
    "marker-in-statement",
    "empty-up",
    "empty-down",
    "statement-after-irreversible",
    "second-statement",
    "duplicate-version",
    "version-gap",
    "sequence-number-gap",
    "duplicate-sequence-number",
    "unknown-row-format",
    "unknown-row-kind",
    "bad-row",
];

/// An error as the JSON of a case or a probe names it: its kind, and the details beside it. There
/// is one variant for each set of details. A set that is not here cannot be read, and a set that
/// belongs to another kind is not equal to the details of the core's error.
// Keep `deny_unknown_fields`: without it a case with a detail too many can pass, and no test fails.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub(super) enum ExpectedError {
    Character {
        kind: String,
        file: String,
        line: usize,
        character: String,
    },
    Line {
        kind: String,
        file: String,
        line: usize,
    },
    File {
        kind: String,
        file: String,
    },
    WrongType {
        kind: String,
        key: String,
        expected: String,
    },
    Key {
        kind: String,
        key: String,
    },
    Number {
        kind: String,
        value: i64,
    },
    Text {
        kind: String,
        value: String,
    },
    Duplicate {
        kind: String,
        version: u64,
        files: Vec<String>,
    },
    Gap {
        kind: String,
        missing: u64,
    },
    Row {
        kind: String,
        seq: u64,
    },
    RowNumber {
        kind: String,
        seq: u64,
        value: u64,
    },
    RowText {
        kind: String,
        seq: u64,
        value: String,
    },
    NoDetails {
        kind: String,
    },
}

impl ExpectedError {
    pub(super) fn kind(&self) -> &str {
        match self {
            Self::Character { kind, .. }
            | Self::Line { kind, .. }
            | Self::File { kind, .. }
            | Self::WrongType { kind, .. }
            | Self::Key { kind, .. }
            | Self::Number { kind, .. }
            | Self::Text { kind, .. }
            | Self::Duplicate { kind, .. }
            | Self::Gap { kind, .. }
            | Self::Row { kind, .. }
            | Self::RowNumber { kind, .. }
            | Self::RowText { kind, .. }
            | Self::NoDetails { kind } => kind,
        }
    }

    /// Every detail that the message of this error must show to a reader.
    pub(super) fn shown_details(&self) -> Vec<String> {
        match self {
            Self::Character {
                file,
                line,
                character,
                ..
            } => vec![file.clone(), line.to_string(), character.clone()],
            Self::Line { file, line, .. } => vec![file.clone(), line.to_string()],
            Self::File { file, .. } => vec![file.clone()],
            Self::WrongType { key, expected, .. } => vec![key.clone(), expected.clone()],
            Self::Key { key, .. } => vec![key.clone()],
            Self::Number { value, .. } => vec![value.to_string()],
            Self::Text { value, .. } => vec![value.clone()],
            Self::Duplicate { version, files, .. } => {
                let mut shown = vec![version.to_string()];
                shown.extend(files.iter().cloned());
                shown
            }
            Self::Gap { missing, .. } => vec![missing.to_string()],
            Self::Row { seq, .. } => vec![seq.to_string()],
            Self::RowNumber { seq, value, .. } => vec![seq.to_string(), value.to_string()],
            Self::RowText { seq, value, .. } => vec![seq.to_string(), value.clone()],
            Self::NoDetails { .. } => Vec::new(),
        }
    }
}

impl From<&SourceError> for ExpectedError {
    fn from(error: &SourceError) -> Self {
        let kind = error.kind().to_string();
        match error.clone() {
            // The message is for people and is not part of the format, so no case compares it.
            SourceError::SettingsNotToml { .. } => Self::NoDetails { kind },
            SourceError::UnknownSetting { key } => Self::Key { kind, key },
            SourceError::SettingWrongType { key, expected } => Self::WrongType {
                kind,
                key: key.to_string(),
                expected: expected.to_string(),
            },
            SourceError::UnsupportedFormat { value } => Self::Number { kind, value },
            SourceError::UnknownNumbering { value } | SourceError::BadLedgerDatabase { value } => {
                Self::Text { kind, value }
            }
            SourceError::PathSeparator { file }
            | SourceError::BadSettingsFileName { file }
            | SourceError::BadFileName { file }
            | SourceError::VersionZero { file }
            | SourceError::VersionTooLarge { file }
            | SourceError::MigrationNotUtf8 { file } => Self::File { kind, file },
            SourceError::BadText {
                file,
                line,
                problem,
            } => match problem {
                TextProblem::UnexpectedCharacter { character } => Self::Character {
                    kind,
                    file,
                    line,
                    character: format!("U+{:04X}", u32::from(character)),
                },
                // Each one is named, so that the compiler asks for the details of a new problem.
                TextProblem::UnclosedString
                | TextProblem::UnclosedQuotedName
                | TextProblem::UnclosedBlockComment
                | TextProblem::UnclosedHeredoc
                | TextProblem::AmbiguousNumberEnd
                | TextProblem::InsertFormatData
                | TextProblem::StatementAfterValues
                | TextProblem::SemicolonInValues
                | TextProblem::MissingMarker
                | TextProblem::BadMarker
                | TextProblem::DuplicateMarker
                | TextProblem::MarkerInStatement
                | TextProblem::EmptyUp
                | TextProblem::EmptyDown
                | TextProblem::StatementAfterIrreversible
                | TextProblem::SecondStatement => Self::Line { kind, file, line },
            },
            SourceError::DuplicateVersion { version, files } => Self::Duplicate {
                kind,
                version,
                files,
            },
            SourceError::VersionGap { missing } => Self::Gap { kind, missing },
        }
    }
}

impl From<&LedgerError> for ExpectedError {
    fn from(error: &LedgerError) -> Self {
        let kind = error.kind().to_string();
        match error.clone() {
            LedgerError::SequenceNumberGap { missing } => Self::Gap { kind, missing },
            LedgerError::DuplicateSequenceNumber {
                sequence_number: seq,
            }
            | LedgerError::BadRow {
                sequence_number: seq,
            } => Self::Row { kind, seq },
            LedgerError::UnknownRowFormat {
                sequence_number: seq,
                value,
            } => Self::RowNumber {
                kind,
                seq,
                value: u64::from(value),
            },
            LedgerError::UnknownRowKind {
                sequence_number: seq,
                value,
            } => Self::RowText { kind, seq, value },
        }
    }
}
