//! The settings a source declares in `housemartin.toml`, and the reader for that file.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use core::fmt;

use serde::de::{self, IgnoredAny, MapAccess, SeqAccess, Unexpected, Visitor};
use serde::{Deserialize, Deserializer};

use super::error::SourceError;

/// The name of the settings file, which sits beside the migrations.
pub(crate) const FILE_NAME: &str = "housemartin.toml";

/// What a source declares about itself. A source with no settings file gets [`Settings::default`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    format: FormatVersion,
    numbering: Numbering,
    one_statement_per_migration: bool,
    ledger_database: String,
}

impl Settings {
    /// The format version the source is written for.
    #[must_use]
    pub fn format(&self) -> FormatVersion {
        self.format
    }

    /// How the source numbers its versions.
    #[must_use]
    pub fn numbering(&self) -> Numbering {
        self.numbering
    }

    /// Whether the up and the down of a migration may each hold only one statement. When this is
    /// true, reading a source refuses a second statement in either one.
    #[must_use]
    pub fn one_statement_per_migration(&self) -> bool {
        self.one_statement_per_migration
    }

    /// The name that the source gives for the database that holds the ledger.
    #[must_use]
    pub fn ledger_database(&self) -> &str {
        &self.ledger_database
    }

    /// Whether `name` obeys the rule for the name of the ledger's database: ASCII letters, digits
    /// and underscores, at least one of them, and no digit first. The setting
    /// `ledger_database` is checked with this rule when the settings file is read. A caller that
    /// takes the name from somewhere else checks it with this function.
    #[must_use]
    pub fn is_ledger_database_name(name: &str) -> bool {
        let mut characters = name.chars();
        characters
            .next()
            .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
            && characters.all(|rest| rest.is_ascii_alphanumeric() || rest == '_')
    }

    pub(crate) fn read(file: Option<&[u8]>) -> Result<Self, SourceError> {
        let Some(bytes) = file else {
            return Ok(Self::default());
        };
        let text = core::str::from_utf8(bytes).map_err(|error| SourceError::SettingsNotToml {
            message: format!("the file is not UTF-8 text ({error})"),
        })?;
        // The second read cannot fail once the first has passed: every key of `SettingsFile` takes
        // a value of any type. The two share one `?`, so that every exit can be tested.
        let parsed: SettingsFile = toml::from_str::<TomlValue>(text)
            .and_then(|_| toml::from_str(text))
            .map_err(|error| SourceError::SettingsNotToml {
                message: error.to_string(),
            })?;
        parsed.into_settings()
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            format: FormatVersion::V1,
            numbering: Numbering::Counter,
            one_statement_per_migration: false,
            ledger_database: String::from("housemartin"),
        }
    }
}

/// The format a source is written for. Only format 1 exists.
///
/// The discriminant is the number that a settings file and a row of the ledger hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u16)]
pub enum FormatVersion {
    /// Format version 1, a draft that may change until the first release.
    V1 = 1,
}

/// How a source numbers its versions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Numbering {
    /// Versions are 1 to n with no gap. This is the default.
    #[default]
    Counter,
    /// Versions are any positive whole numbers, such as a date and time, and gaps are allowed.
    Timestamp,
}

/// The settings file as TOML gives it. A value of the wrong type is read only as the fact that its
/// type is wrong, so that the error can name its key. A key that is not a setting is kept by its
/// name, without its value.
#[derive(Deserialize)]
struct SettingsFile {
    format: Option<Field<i64>>,
    numbering: Option<Field<String>>,
    one_statement_per_migration: Option<Field<bool>>,
    ledger_database: Option<Field<String>>,
    #[serde(flatten)]
    unknown: BTreeMap<String, IgnoredAny>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Field<T> {
    Valid(T),
    WrongType(IgnoredAny),
}

/// Any TOML value. Reading one refuses an integer that does not fit in 64 bits with a sign,
/// anywhere inside it: TOML forbids such an integer, but the `toml` crate accepts it.
struct TomlValue;

impl<'de> Deserialize<'de> for TomlValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(TomlValueVisitor)
    }
}

struct TomlValueVisitor;

impl<'de> Visitor<'de> for TomlValueVisitor {
    type Value = TomlValue;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("an integer that fits in 64 bits with a sign")
    }

    fn visit_bool<E>(self, _: bool) -> Result<TomlValue, E> {
        Ok(TomlValue)
    }

    fn visit_i64<E>(self, _: i64) -> Result<TomlValue, E> {
        Ok(TomlValue)
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<TomlValue, E> {
        i64::try_from(value)
            .map(|_| TomlValue)
            .map_err(|_| E::invalid_value(Unexpected::Unsigned(value), &self))
    }

    fn visit_f64<E>(self, _: f64) -> Result<TomlValue, E> {
        Ok(TomlValue)
    }

    fn visit_str<E>(self, _: &str) -> Result<TomlValue, E> {
        Ok(TomlValue)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<TomlValue, A::Error> {
        while items.next_element::<TomlValue>()?.is_some() {}
        Ok(TomlValue)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<TomlValue, A::Error> {
        while entries.next_entry::<IgnoredAny, TomlValue>()?.is_some() {}
        Ok(TomlValue)
    }
}

impl SettingsFile {
    /// Checks the settings in a fixed order, so that one file always gives the same first error.
    fn into_settings(self) -> Result<Settings, SourceError> {
        let defaults = Settings::default();
        if let Some(key) = self.unknown.into_keys().next() {
            return Err(SourceError::UnknownSetting { key });
        }
        let format = match value_of(self.format, "format", "integer")? {
            None => defaults.format,
            Some(value) if value == FormatVersion::V1 as i64 => FormatVersion::V1,
            Some(value) => return Err(SourceError::UnsupportedFormat { value }),
        };
        let numbering = match value_of(self.numbering, "numbering", "string")?.as_deref() {
            None => defaults.numbering,
            Some("counter") => Numbering::Counter,
            Some("timestamp") => Numbering::Timestamp,
            Some(value) => {
                return Err(SourceError::UnknownNumbering {
                    value: value.to_string(),
                });
            }
        };
        let one_statement_per_migration = value_of(
            self.one_statement_per_migration,
            "one_statement_per_migration",
            "boolean",
        )?
        .unwrap_or(defaults.one_statement_per_migration);
        let ledger_database = match value_of(self.ledger_database, "ledger_database", "string")? {
            None => defaults.ledger_database,
            Some(value) if Settings::is_ledger_database_name(&value) => value,
            Some(value) => return Err(SourceError::BadLedgerDatabase { value }),
        };
        Ok(Settings {
            format,
            numbering,
            one_statement_per_migration,
            ledger_database,
        })
    }
}

fn value_of<T>(
    field: Option<Field<T>>,
    key: &'static str,
    expected: &'static str,
) -> Result<Option<T>, SourceError> {
    match field {
        None => Ok(None),
        Some(Field::Valid(value)) => Ok(Some(value)),
        Some(Field::WrongType(_)) => Err(SourceError::SettingWrongType { key, expected }),
    }
}
