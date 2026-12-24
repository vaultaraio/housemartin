//! `new` writes the next migration file into the source folder, for its author to fill in.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::command_line::error::{CommandLineError, write_result};
use crate::{Numbering, Source, read_folder};

/// The text of a new file. It is not a sound migration until the up is written, so that a
/// migration with nothing in it is never applied.
const TEMPLATE: &str = "\
-- Write the up here: the statements that make the change. End each one with a semicolon.

-- housemartin:down
-- Write the down here, below this comment: the statements that undo the up. If the
-- change cannot be undone, change `down` to `irreversible` in the line above this comment.
";

const FEWEST_COUNTER_DIGITS: usize = 4;

/// Writes the next migration of the source in `folder`, named after `typed`, and says where. The
/// folder is made if it is missing.
pub(crate) fn new_migration(
    folder: &Path,
    typed: &str,
    out: &mut dyn Write,
) -> Result<(), CommandLineError> {
    // The name is checked first, so that a bad one creates nothing.
    let name = fit_name(typed).ok_or_else(|| CommandLineError::BadMigrationName {
        name: typed.to_owned(),
    })?;
    fs::create_dir_all(folder).map_err(|error| CommandLineError::FolderNotCreated {
        path: folder.to_path_buf(),
        error,
    })?;
    let source = read_folder(folder)?;
    let (version, digits) = next_version(&source);
    if let Some(taken) = source
        .migrations()
        .iter()
        .find(|migration| migration.version().get() == version)
    {
        return Err(CommandLineError::VersionTaken {
            version,
            file: taken.file_name().to_owned(),
        });
    }
    let path = folder.join(format!("{version:0digits$}_{name}.sql"));
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .and_then(|mut file| file.write_all(TEMPLATE.as_bytes()))
        .map_err(|error| CommandLineError::FileNotWritten {
            path: path.clone(),
            error,
        })?;
    write_result(out, format_args!("{}\n", path.display()))
}

/// The name of a migration as the rule for file names allows it, made from what a person typed:
/// lowercase ASCII letters and digits, with one underscore where anything else stood between them.
fn fit_name(typed: &str) -> Option<String> {
    let words: Vec<&str> = typed
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    (!words.is_empty()).then(|| words.join("_").to_ascii_lowercase())
}

/// The version of the next migration, and the fewest digits to write it with.
fn next_version(source: &Source) -> (u64, usize) {
    match source.settings().numbering() {
        Numbering::Counter => {
            let migrations = source.migrations();
            let highest = migrations.last().map_or(0, |last| last.version().get());
            let longest = migrations
                .iter()
                .filter_map(|migration| migration.file_name().split_once('_'))
                .map(|(digits, _)| digits.len())
                .fold(FEWEST_COUNTER_DIGITS, usize::max);
            (highest + 1, longest)
        }
        Numbering::Timestamp => {
            // This fails only for a clock set before 1970, which then counts as the start of 1970.
            let since_1970 = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default();
            (utc_version(since_1970.as_secs()), 0)
        }
    }
}

/// The date and time in UTC, `seconds` after the start of 1970, as the number `YYYYMMDDHHMMSS`.
fn utc_version(seconds: u64) -> u64 {
    let (days, second_of_day) = (seconds / 86_400, seconds % 86_400);
    // Howard Hinnant's algorithm `civil_from_days`. It counts from 1 March of the year 0, so that
    // the leap day is the last day of a year, and in eras of 400 years, which all have the same
    // number of days.
    let shifted_days = days + 719_468;
    let (era, day_of_era) = (shifted_days / 146_097, shifted_days % 146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    // Month 0 is March.
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = era * 400 + year_of_era + u64::from(month <= 2);

    let date = year * 10_000 + month * 100 + day;
    let hour = second_of_day / 3600;
    let minute = second_of_day % 3600 / 60;
    let time = hour * 10_000 + minute * 100 + second_of_day % 60;
    date * 1_000_000 + time
}

#[cfg(test)]
mod tests {
    use super::utc_version;

    #[test]
    fn a_time_in_seconds_is_its_utc_date_and_time_as_a_version() {
        // Each pair is a number of seconds and what `date -u -r <seconds> +%Y%m%d%H%M%S` printed
        // for it on macOS 27.2.1 on 23 December 2026.
        let captured = [
            (0, 19_700_101_000_000),
            (86_399, 19_700_101_235_959),
            (86_400, 19_700_102_000_000),
            (68_169_599, 19_720_228_235_959),
            (68_169_600, 19_720_229_000_000),
            (951_782_399, 20_000_228_235_959),
            (951_782_400, 20_000_229_000_000),
            (951_868_799, 20_000_229_235_959),
            (951_868_800, 20_000_301_000_000),
            (1_078_099_199, 20_040_229_235_959),
            (1_709_164_800, 20_240_229_000_000),
            (1_709_251_200, 20_240_301_000_000),
            (1_735_689_599, 20_241_231_235_959),
            (1_735_689_600, 20_250_101_000_000),
            (1_798_036_205, 20_261_223_143_005),
            (4_107_455_999, 21_000_227_235_959),
            (4_107_456_000, 21_000_228_000_000),
            (4_107_542_399, 21_000_228_235_959),
            (4_107_542_400, 21_000_301_000_000),
            (13_569_465_599, 23_991_231_235_959),
            (13_569_465_600, 24_000_101_000_000),
            (253_402_300_799, 99_991_231_235_959),
        ];

        for (seconds, version) in captured {
            assert_eq!(utc_version(seconds), version, "{seconds}");
        }
    }
}
