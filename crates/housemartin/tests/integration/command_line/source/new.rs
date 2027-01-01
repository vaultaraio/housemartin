//! `new` writes the next migration file into the source folder.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
#[cfg(unix)]
use std::process::Command;
use std::process::ExitCode;

use crate::command_line::{Ran, SOUND, TestFolder, tool_in};

/// The settings file of a source with timestamp numbering.
const TIMESTAMP: &str = "numbering = \"timestamp\"\n";

/// The text of the file that `new` writes.
const NEW_FILE: &str = "\
-- Write the up here: the statements that make the change. End each one with a semicolon.

-- housemartin:down
-- Write the down here, below this comment: the statements that undo the up. If the
-- change cannot be undone, change `down` to `irreversible` in the line above this comment.
";

/// The name of the file that `new` says it wrote into `folder`.
fn written_file(ran: &Ran, folder: &Path) -> String {
    assert_eq!(ran.status, ExitCode::SUCCESS, "{}", ran.err);
    assert_eq!(ran.err, "");
    let path = ran
        .out
        .strip_suffix('\n')
        .unwrap_or_else(|| panic!("no line end after the path: {}", ran.out));
    let name = Path::new(path)
        .file_name()
        .unwrap_or_else(|| panic!("the path names no file: {path}"))
        .to_string_lossy()
        .into_owned();
    assert_eq!(path, folder.join(&name).display().to_string());
    assert!(folder.join(&name).is_file(), "{name} is not there");
    name
}

/// The names of what a folder holds.
fn entries(folder: &Path) -> BTreeSet<String> {
    let unreadable = |error| -> ! { panic!("the test cannot list {}: {error}", folder.display()) };
    fs::read_dir(folder)
        .unwrap_or_else(|error| unreadable(error))
        .map(|entry| {
            let entry = entry.unwrap_or_else(|error| unreadable(error));
            entry.file_name().to_string_lossy().into_owned()
        })
        .collect()
}

#[track_caller]
fn assert_refused(ran: &Ran, kind: &str) {
    assert_eq!(ran.status, ExitCode::FAILURE, "{}", ran.out);
    assert_eq!(ran.out, "");
    assert!(
        ran.err.starts_with(&format!("error ({kind}): ")),
        "{}",
        ran.err
    );
}

#[test]
fn counter_numbering_gives_the_next_version_with_the_digits_of_the_source() {
    let cases: [(&str, &[&str], &str); 4] = [
        ("empty", &[], "0001_add_users.sql"),
        ("two", &["0001_a.sql", "0002_b.sql"], "0003_add_users.sql"),
        ("five-digits", &["00001_a.sql"], "00002_add_users.sql"),
        ("one-digit", &["1_a.sql"], "0002_add_users.sql"),
    ];

    for (case, files, expected) in cases {
        let folder = TestFolder::new(&format!("counter-{case}"));
        for file in files {
            folder.write(file, SOUND);
        }

        let ran = tool_in(&folder.path, &["new", "add users"]);

        assert_eq!(written_file(&ran, &folder.path), expected, "{case}");
    }
}

// This test exists on Unix only, because it asks the program `date` for the time.
#[cfg(unix)]
#[test]
fn timestamp_numbering_gives_the_time_in_utc() {
    let now = || {
        let output = Command::new("date")
            .args(["-u", "+%Y%m%d%H%M%S"])
            .output()
            .expect("the test runs date");
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    };
    let folder = TestFolder::new("timestamp");
    folder.write("housemartin.toml", TIMESTAMP);

    let before = now();
    let ran = tool_in(&folder.path, &["new", "add users"]);
    let after = now();

    let name = written_file(&ran, &folder.path);
    let version = name
        .strip_suffix("_add_users.sql")
        .expect("the file is named after the migration");
    // Both sides have 14 digits, so the order of the text is the order of the numbers.
    assert_eq!(version.len(), 14, "{name}");
    assert!(
        before.as_str() <= version && version <= after.as_str(),
        "{before} {version} {after}"
    );
}

#[test]
fn a_version_that_is_taken_is_refused() {
    // The two calls must fall in one second of the clock. When the second changes between them,
    // the next try starts again in another folder.
    for attempt in 1..=5 {
        let folder = TestFolder::new(&format!("taken-{attempt}"));
        folder.write("housemartin.toml", TIMESTAMP);
        let first = written_file(&tool_in(&folder.path, &["new", "first"]), &folder.path);
        folder.write(&first, SOUND);

        let ran = tool_in(&folder.path, &["new", "second"]);
        if ran.status == ExitCode::SUCCESS {
            continue;
        }

        assert_refused(&ran, "version-taken");
        let version = first.trim_end_matches("_first.sql");
        assert!(
            ran.err.contains(&format!("version {version} is taken")) && ran.err.contains(&first),
            "{}",
            ran.err
        );
        assert_eq!(
            entries(&folder.path),
            BTreeSet::from([first, "housemartin.toml".to_owned()])
        );
        return;
    }
    panic!("the clock changed its second between the two calls, five times in a row");
}

#[test]
fn a_missing_folder_is_created() {
    let folder = TestFolder::new("missing-folder");
    let source = folder.path.join("db").join("migrations");

    let ran = tool_in(&source, &["new", "add users"]);

    assert_eq!(written_file(&ran, &source), "0001_add_users.sql");
}

#[test]
fn a_name_is_made_to_fit_the_rule_for_file_names() {
    let cases = [
        ("Add Users", "add_users"),
        ("  add--trades  table! ", "add_trades_table"),
        ("2026 report", "2026_report"),
        ("Straße größe", "stra_e_gr_e"),
        ("__a__", "a"),
    ];

    for (number, (typed, part)) in cases.into_iter().enumerate() {
        let folder = TestFolder::new(&format!("name-{number}"));

        let ran = tool_in(&folder.path, &["new", typed]);

        assert_eq!(
            written_file(&ran, &folder.path),
            format!("0001_{part}.sql"),
            "{typed}"
        );
        // The core checks the name of a file before its text, so this error says that the name
        // is accepted.
        let error = housemartin::read_folder(&folder.path).expect_err("the up is not written");
        assert_eq!(error.kind(), "empty-up", "{typed}: {error}");
    }
}

#[test]
fn a_name_that_cannot_be_made_to_fit_is_refused_and_nothing_is_written() {
    let folder = TestFolder::new("bad-name");
    let source = folder.path.join("migrations");

    for typed in ["", "!!!", "___", "ßß"] {
        let ran = tool_in(&source, &["new", typed]);

        assert_refused(&ran, "bad-migration-name");
        assert!(
            ran.err.contains(&format!("`{typed}`"))
                && ran.err.contains("lowercase letters")
                && ran.err.contains("digits and underscores"),
            "{}",
            ran.err
        );
        assert!(!source.exists(), "{typed}: the folder was created");
    }
}

#[test]
fn a_source_with_an_error_is_refused_and_nothing_is_written() {
    let folder = TestFolder::new("new-in-unsound");
    folder.write("0001_a.sql", "SELECT 1;\n");
    let checked = tool_in(&folder.path, &["check"]);

    let ran = tool_in(&folder.path, &["new", "add users"]);

    assert_refused(&ran, "missing-marker");
    assert_eq!(ran.err, checked.err);
    assert_eq!(
        entries(&folder.path),
        BTreeSet::from(["0001_a.sql".to_owned()])
    );
}

#[test]
fn what_stands_at_the_path_of_the_new_file_is_never_overwritten() {
    let folder = TestFolder::new("never-overwritten");
    // An empty folder adds no file to the source, so the source is sound with no migration.
    let taken = folder.path.join("0001_add_users.sql");
    fs::create_dir(&taken).expect("the test makes a folder");

    let ran = tool_in(&folder.path, &["new", "add users"]);

    assert_refused(&ran, "file-not-written");
    assert!(
        ran.err.contains(&taken.display().to_string()),
        "{}",
        ran.err
    );
    assert!(taken.is_dir());
}

#[test]
fn a_folder_that_cannot_be_created_is_refused() {
    let folder = TestFolder::new("folder-not-created");
    let source = folder.write("a-file", "").join("migrations");

    let ran = tool_in(&source, &["new", "add users"]);

    assert_refused(&ran, "folder-not-created");
    assert!(
        ran.err.contains(&source.display().to_string()),
        "{}",
        ran.err
    );
}

#[test]
fn right_after_new_check_names_the_file_and_says_what_to_write() {
    let folder = TestFolder::new("check-after-new");
    let file = written_file(
        &tool_in(&folder.path, &["new", "create trades"]),
        &folder.path,
    );
    let text = fs::read_to_string(folder.path.join(&file)).expect("the test reads the file");
    assert_eq!(text, NEW_FILE);

    let ran = tool_in(&folder.path, &["check"]);

    assert_eq!(ran.status, ExitCode::FAILURE);
    assert_eq!(ran.out, "");
    assert_eq!(
        ran.err,
        "error (empty-up): migration file `0001_create_trades.sql` has no statement before the marker on line 3; write the statements of the up before it\n"
    );

    let written = text.replace(
        "\n\n-- housemartin:down\n",
        "\nSELECT 1;\n-- housemartin:down\n",
    ) + "SELECT 2;\n";
    folder.write(&file, &written);
    let ran = tool_in(&folder.path, &["check"]);

    assert_eq!(ran.status, ExitCode::SUCCESS, "{}", ran.err);
    assert_eq!(ran.out, "the source is sound: 1 migration\n");
}
