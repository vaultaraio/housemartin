//! The standalone tool as a process: its own name and version, and the source folder that it takes
//! when none is named.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A folder of one test, removed with all that is in it when the test ends, also when it fails.
struct TestFolder {
    path: PathBuf,
}

impl TestFolder {
    fn new(test: &str) -> Self {
        let path = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("standalone-{}-{test}", std::process::id()));
        // This fails if the folder is already there, so a test removes only what it made itself.
        fs::create_dir(&path)
            .unwrap_or_else(|error| panic!("the test cannot make {}: {error}", path.display()));
        Self { path }
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        // A folder that stays behind must not fail a test.
        fs::remove_dir_all(&self.path).ok();
    }
}

/// Runs the tool in `folder` and gives its status, standard output and standard error.
fn housemartin(folder: &Path, arguments: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_housemartin"))
        .args(arguments)
        .current_dir(folder)
        .output()
        .unwrap_or_else(|error| panic!("the housemartin binary does not start: {error}"));
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn the_tool_makes_a_migration_and_checks_it_in_the_default_folder() {
    let folder = TestFolder::new("default-folder");
    let written = Path::new("migrations").join("0001_create_trades.sql");

    let (status, out, err) = housemartin(&folder.path, &["new", "create trades"]);
    assert_eq!(status, Some(0), "{err}");
    assert_eq!(out, format!("{}\n", written.display()));
    assert_eq!(err, "");
    assert!(folder.path.join(&written).is_file());

    let (status, out, err) = housemartin(&folder.path, &["check"]);
    assert_eq!(status, Some(1), "{out}");
    assert_eq!(out, "");
    assert!(err.starts_with("error (empty-up): "), "{err}");
}

#[test]
fn the_version_is_the_name_and_the_version_of_the_tool() {
    let folder = TestFolder::new("version");

    let ran = housemartin(&folder.path, &["--version"]);

    let version = format!("housemartin {}\n", env!("CARGO_PKG_VERSION"));
    assert_eq!(ran, (Some(0), version, String::new()));
}
