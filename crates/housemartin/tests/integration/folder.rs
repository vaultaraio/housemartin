//! Reads sources from real folders: those of the conformance suite and ones that a test makes for
//! itself.

use std::collections::BTreeMap;
#[cfg(target_os = "linux")]
use std::ffi::OsStr;
use std::fs;
#[cfg(unix)]
use std::fs::Permissions;
use std::io::ErrorKind;
#[cfg(target_os = "linux")]
use std::os::unix::ffi::OsStrExt;
#[cfg(unix)]
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use housemartin::{FolderError, Source, UpCommand};
use serde::Deserialize;
use serde::de::IgnoredAny;

use super::target::Target;

/// A folder of one test, removed with all that is in it when the test ends, also when it fails.
struct TestFolder {
    path: PathBuf,
}

impl TestFolder {
    fn new(test: &str) -> Self {
        let path =
            Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{}-{test}", std::process::id()));
        // This fails if the folder is already there, so a test removes only what it made itself.
        fs::create_dir(&path)
            .unwrap_or_else(|error| panic!("the test cannot make {}: {error}", path.display()));
        Self { path }
    }

    fn write(&self, name: impl AsRef<Path>, contents: &str) -> PathBuf {
        let path = self.path.join(name);
        fs::write(&path, contents)
            .unwrap_or_else(|error| panic!("the test cannot write {}: {error}", path.display()));
        path
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        // A folder that stays behind must not fail a test.
        fs::remove_dir_all(&self.path).ok();
    }
}

/// What a case expects, as far as this test reads it.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Expected {
    Ok(IgnoredAny),
    Error { kind: String },
}

/// The test's own listing of a source, to give the core the same files without the library.
fn list_files(folder: &Path, prefix: &str, files: &mut BTreeMap<String, Vec<u8>>) {
    let unreadable = |error| -> ! { panic!("the test cannot read {}: {error}", folder.display()) };
    for entry in fs::read_dir(folder).unwrap_or_else(|error| unreadable(error)) {
        let entry = entry.unwrap_or_else(|error| unreadable(error));
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        if entry.path().is_dir() {
            list_files(&entry.path(), &format!("{name}/"), files);
        } else {
            let bytes = fs::read(entry.path()).unwrap_or_else(|error| unreadable(error));
            files.insert(name, bytes);
        }
    }
}

#[test]
fn every_conformance_source_reads_from_its_folder_as_the_core_reads_its_files() {
    let empty = TestFolder::new("empty-source");
    for suite in ["read", "statements"] {
        // The path is relative on purpose, to show that the library reads such a path from the
        // working folder.
        let cases: Vec<PathBuf> = fs::read_dir(Path::new("../../conformance").join(suite))
            .expect("the test lists the cases")
            .map(|case| case.expect("the test lists the cases").path())
            .collect();
        assert!(!cases.is_empty(), "{suite}/ holds no case");
        for case in cases {
            let name = case.display();
            let mut folder = case.join("source");
            // Git holds no empty folder, so a case with no files has no `source/`.
            if !folder.exists() {
                folder.clone_from(&empty.path);
            }
            let read = housemartin::read_folder(&folder);

            let expected = fs::read(case.join("expected.json"))
                .unwrap_or_else(|error| panic!("{name}: cannot read expected.json: {error}"));
            let expected: Expected = serde_json::from_slice(&expected)
                .unwrap_or_else(|error| panic!("{name}: cannot read expected.json: {error}"));
            match (&read, expected) {
                (Ok(_), Expected::Ok(_)) => {}
                (Err(error), Expected::Error { kind }) => assert_eq!(error.kind(), kind, "{name}"),
                (read, _) => panic!("{name}: not what the case expects: {read:?}"),
            }

            let mut files = BTreeMap::new();
            list_files(&folder, "", &mut files);
            let read = read.map_err(|error| match error {
                FolderError::Source(error) => error,
                other => panic!("{name}: {other}"),
            });
            assert_eq!(read, Source::read(files), "{name}");
        }
    }
}

#[test]
fn a_folder_that_is_missing_or_is_a_file_is_refused_with_what_the_system_answered() {
    let folder = TestFolder::new("missing-or-a-file");
    let cases = [
        (folder.path.join("missing"), ErrorKind::NotFound),
        (folder.write("a-file", ""), ErrorKind::NotADirectory),
    ];

    for (given, answer) in cases {
        let error = housemartin::read_folder(&given).expect_err("there is no folder to read");

        assert_eq!(error.kind(), "folder-not-read");
        let message = error.to_string();
        let FolderError::FolderNotRead { path, error } = error else {
            panic!("expected a folder that is not read, got {message}");
        };
        assert_eq!(path, given);
        assert_eq!(error.kind(), answer);
        assert!(
            message.contains(&given.display().to_string())
                && message.contains(&error.to_string())
                && message.contains("give the path of the folder that holds the migration files"),
            "{message}"
        );
    }
}

#[cfg(unix)]
#[test]
fn an_entry_that_cannot_be_read_is_refused_with_what_the_system_answered() {
    let folder = TestFolder::new("cannot-be-read");
    let migration = folder.write("0001_a.sql", "SELECT 1;\n-- housemartin:irreversible\n");
    fs::set_permissions(&migration, Permissions::from_mode(0o000))
        .expect("the test takes away the right to read its file");

    let error = housemartin::read_folder(&folder.path).expect_err(
        "the file cannot be read; this test cannot pass for a user who may read every file, such \
         as root",
    );

    assert_eq!(error.kind(), "entry-not-read");
    let message = error.to_string();
    let FolderError::EntryNotRead { path, error } = error else {
        panic!("expected an entry that is not read, got {message}");
    };
    assert_eq!(path, migration);
    assert_eq!(error.kind(), ErrorKind::PermissionDenied);
    assert!(
        message.contains(&migration.display().to_string())
            && message.contains(&error.to_string())
            && message.contains("make sure that the program may read every file"),
        "{message}"
    );
}

#[cfg(unix)]
#[test]
fn a_symbolic_link_is_refused_and_not_followed() {
    let folder = TestFolder::new("symbolic-link");
    let migration = folder.write("0001_a.sql", "SELECT 1;\n-- housemartin:irreversible\n");
    // The core refuses a file in a subfolder. The error for the link comes first, because every
    // entry is read before the core sees a file.
    fs::create_dir(folder.path.join("sub")).expect("the test makes a subfolder");
    folder.write("sub/0002_b.sql", "SELECT 2;\n-- housemartin:irreversible\n");
    let link = folder.path.join("0003_c.sql");
    symlink(&migration, &link).expect("the test makes a symbolic link");

    let error = housemartin::read_folder(&folder.path).expect_err("a link is refused");

    assert_eq!(error.kind(), "neither-file-nor-folder");
    let message = error.to_string();
    let FolderError::NeitherFileNorFolder { path } = error else {
        panic!("expected an entry that is neither a file nor a folder, got {message}");
    };
    assert_eq!(path, link);
    assert!(
        message.contains(&link.display().to_string())
            && message.contains("symbolic link")
            && message.contains("put the file itself in the folder in place of a link")
            && message.contains("move anything else out of the source folder"),
        "{message}"
    );
}

// This test runs on Linux only, because APFS on macOS refuses to create a file with such a name,
// with "Illegal byte sequence (os error 92)" (checked on macOS 27.2.1 on 22 December 2026).
#[cfg(target_os = "linux")]
#[test]
fn a_name_that_is_not_utf8_is_refused() {
    let folder = TestFolder::new("name-not-utf8");
    let file = folder.write(OsStr::from_bytes(b"0001_\xFF.sql"), "SELECT 1;\n");

    let error = housemartin::read_folder(&folder.path).expect_err("the name is refused");

    assert_eq!(error.kind(), "name-not-utf8");
    let message = error.to_string();
    let FolderError::NameNotUtf8 { path } = error else {
        panic!("expected a name that is not UTF-8, got {message}");
    };
    assert_eq!(path, file);
    assert!(
        message.contains(&file.display().to_string())
            && message.contains("rename it, or move it out of the source folder"),
        "{message}"
    );
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_source_read_from_a_folder_is_applied() {
    let target = Target::new().await;
    let folder = TestFolder::new("applied");
    folder.write(
        "housemartin.toml",
        &format!("ledger_database = \"{}\"\n", target.ledger),
    );
    folder.write(
        "0001_create_trades.sql",
        &format!(
            "CREATE TABLE {0}.trades (id UInt64) ENGINE = MergeTree ORDER BY id;\n\
             -- housemartin:down\n\
             DROP TABLE {0}.trades;\n",
            target.data
        ),
    );

    let source = housemartin::read_folder(&folder.path).expect("the folder holds a source");
    let plan = housemartin::runner!(target.client.clone(), source)
        .up(UpCommand::All)
        .await
        .expect("the source is applied");

    let planned: Vec<&str> = plan.migrations().iter().map(|one| one.name()).collect();
    assert_eq!(planned, ["create_trades"]);
    assert!(target.has_table(&target.data, "trades").await);
    let state = target.state().await;
    let applied: Vec<u64> = state
        .migrations()
        .iter()
        .filter(|(_, migration)| migration.applied().is_some())
        .map(|(version, _)| version.get())
        .collect();
    assert_eq!(applied, [1]);
    assert!(!target.has_lock().await);
}
