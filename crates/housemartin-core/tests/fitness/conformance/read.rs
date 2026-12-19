//! What a case of reading a source expects, and how the core's result is compared with it.

use std::collections::BTreeMap;

use housemartin_core::{FormatVersion, Numbering, Source, SourceError};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub(super) enum Expected {
    #[serde(rename = "ok")]
    Accepted(ExpectedSource),
    #[serde(rename = "error")]
    Refused(ExpectedError),
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ExpectedSource {
    settings: ExpectedSettings,
    migrations: Vec<ExpectedMigration>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpectedSettings {
    format: u64,
    numbering: ExpectedNumbering,
    one_statement_per_migration: bool,
    ledger_database: String,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum ExpectedNumbering {
    Counter,
    Timestamp,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpectedMigration {
    version: u64,
    name: String,
    file: String,
}

/// The message of `SettingsNotToml` is not compared, so that variant has no details.
/// It is an empty struct variant on purpose: a unit variant would let extra fields through.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub(super) enum ExpectedError {
    SettingsNotToml {},
    UnknownSetting { key: String },
    SettingWrongType { key: String, expected: String },
    UnsupportedFormat { value: i64 },
    UnknownNumbering { value: String },
    BadLedgerDatabase { value: String },
    PathSeparator { file: String },
    BadSettingsFileName { file: String },
    BadFileName { file: String },
    VersionZero { file: String },
    VersionTooLarge { file: String },
    DuplicateVersion { version: u64, files: Vec<String> },
    VersionGap { missing: u64 },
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
            | Self::VersionTooLarge { file } => vec![file.clone()],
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
            SourceError::DuplicateVersion { version, files } => Self::DuplicateVersion {
                version: *version,
                files: files.clone(),
            },
            SourceError::VersionGap { missing } => Self::VersionGap { missing: *missing },
        }
    }
}

impl From<&Source> for ExpectedSource {
    fn from(source: &Source) -> Self {
        let settings = source.settings();
        Self {
            settings: ExpectedSettings {
                format: match settings.format() {
                    FormatVersion::V1 => 1,
                },
                numbering: match settings.numbering() {
                    Numbering::Counter => ExpectedNumbering::Counter,
                    Numbering::Timestamp => ExpectedNumbering::Timestamp,
                },
                one_statement_per_migration: settings.one_statement_per_migration(),
                ledger_database: settings.ledger_database().to_string(),
            },
            migrations: source
                .migrations()
                .iter()
                .map(|migration| ExpectedMigration {
                    version: migration.version().get(),
                    name: migration.name().to_string(),
                    file: migration.file_name().to_string(),
                })
                .collect(),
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

pub(super) fn accepted_problems(
    source: &Source,
    expected: &ExpectedSource,
    files: &BTreeMap<String, Vec<u8>>,
) -> Vec<String> {
    let mut problems = Vec::new();
    let actual = ExpectedSource::from(source);
    if actual != *expected {
        problems.push(format!("expected {expected:?}, got {actual:?}"));
    }
    for migration in source.migrations() {
        if files.get(migration.file_name()).map(Vec::as_slice) != Some(migration.bytes()) {
            problems.push(format!(
                "the bytes of {} are not the bytes of its file",
                migration.file_name()
            ));
        }
    }
    problems
}
