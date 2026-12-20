//! A source as the core reads it: its settings and its migrations in version order.

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use super::error::SourceError;
use super::migration::{Migration, is_sql_file};
use super::settings::{self, Numbering, Settings};

/// A source that obeys the format: its settings and its migrations in version order.
///
/// Only [`Source::read`] makes one, so a `Source` always has its migrations sorted by version,
/// with no version twice and, under counter numbering, no gap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    settings: Settings,
    migrations: Vec<Migration>,
}

impl Source {
    /// Reads a source from its files.
    ///
    /// `files` holds every file of the source by file name, with the bytes of each file. A
    /// file's name is its path from the source folder with `/` between the parts, so a file in a
    /// subfolder has a `/` in its name and is refused. The order in which the files were found
    /// does not change the result.
    ///
    /// The file named exactly `housemartin.toml` holds the settings. Without it, the source gets
    /// the default settings. A file whose name is `housemartin.toml` in other ASCII letter case,
    /// such as `Housemartin.toml`, is refused, so that settings are never skipped without a
    /// message. Any other file whose name does not end in `.sql`, in any ASCII letter case, is
    /// ignored. Every file whose name does end that way is a migration. It must have a valid name
    /// and hold UTF-8 text, which is cut into the statements of its up and of its down.
    ///
    /// # Errors
    /// Returns the first problem found, which is always the same one for the same files. The
    /// settings are checked first. Then each file is checked in byte order of its name: its name
    /// and, for a migration, its version, then its text, then the cut of its text into sections and
    /// statements. Last, the versions of all migrations are compared with each other: first for a
    /// version used twice, then, under counter numbering, for a gap. The format document lists the
    /// errors and the order of the checks.
    pub fn read(mut files: BTreeMap<String, Vec<u8>>) -> Result<Self, SourceError> {
        let settings = Settings::read(files.remove(settings::FILE_NAME).as_deref())?;
        let mut migrations = Vec::new();
        for (file_name, bytes) in files {
            if file_name.contains(['/', '\\']) {
                return Err(SourceError::PathSeparator { file: file_name });
            }
            // The exact name was taken out above, so a match here differs only in letter case.
            if file_name.eq_ignore_ascii_case(settings::FILE_NAME) {
                return Err(SourceError::BadSettingsFileName { file: file_name });
            }
            if is_sql_file(&file_name) {
                migrations.push(Migration::read(file_name, bytes, &settings)?);
            }
        }
        // Keep this sort stable: files with the same version stay in byte order of their names,
        // which is the order the duplicate error lists them in.
        migrations.sort_by_key(Migration::version);
        check_no_duplicate_version(&migrations)?;
        if settings.numbering() == Numbering::Counter {
            check_no_gap(&migrations)?;
        }
        Ok(Self {
            settings,
            migrations,
        })
    }

    /// The settings of the source.
    #[must_use]
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// The migrations in version order.
    #[must_use]
    pub fn migrations(&self) -> &[Migration] {
        &self.migrations
    }
}

/// Checks migrations that are sorted by version. The lowest version used twice is the error.
fn check_no_duplicate_version(migrations: &[Migration]) -> Result<(), SourceError> {
    let same_version = |left: &Migration, right: &Migration| left.version() == right.version();
    match migrations
        .chunk_by(same_version)
        .find(|group| group.len() > 1)
    {
        Some(group) => Err(SourceError::DuplicateVersion {
            version: group[0].version().get(),
            files: group
                .iter()
                .map(|migration| migration.file_name().to_string())
                .collect(),
        }),
        None => Ok(()),
    }
}

/// Checks migrations that are sorted by version and have no duplicate. They must be 1, 2, 3 and so on.
fn check_no_gap(migrations: &[Migration]) -> Result<(), SourceError> {
    let first_missing = migrations
        .iter()
        .zip(1_u64..)
        .find(|(migration, expected)| migration.version().get() != *expected)
        .map(|(_, expected)| expected);
    match first_missing {
        Some(missing) => Err(SourceError::VersionGap { missing }),
        None => Ok(()),
    }
}

// No conformance case can hold these two rules, so these tests are their only check: a checkout on
// Windows refuses a backslash in a file name, and a checkout on macOS or Windows merges two names
// that differ only in letter case.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_backslash_is_a_path_separator() {
        let file = String::from("sub\\0001_a.sql");
        let files = BTreeMap::from([(file.clone(), Vec::new())]);

        assert_eq!(
            Source::read(files),
            Err(SourceError::PathSeparator { file })
        );
    }

    #[test]
    fn a_settings_file_name_in_other_letter_case_is_refused_beside_the_real_one() {
        let files = BTreeMap::from([
            (
                String::from("0001_a.sql"),
                b"SELECT 1;\n-- housemartin:irreversible\n".to_vec(),
            ),
            (String::from("Housemartin.toml"), Vec::new()),
            (String::from("housemartin.toml"), b"format = 1\n".to_vec()),
        ]);

        assert_eq!(
            Source::read(files),
            Err(SourceError::BadSettingsFileName {
                file: String::from("Housemartin.toml")
            })
        );
    }
}
