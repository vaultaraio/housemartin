//! Gives a test a folder of its own, so that tests can run at the same time and none finds the
//! files of another.

use std::fs;
use std::path::{Path, PathBuf};

/// A folder of one test, removed with all that is in it when the test ends, also when it fails.
// SMELL: the tests of the standalone tool and those of the macro are in other packages, and each
// hold their own copy of this code, so a fix must be made in all three.
pub(super) struct TestFolder {
    pub(super) path: PathBuf,
}

impl TestFolder {
    pub(super) fn new(test: &str) -> Self {
        let path =
            Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{}-{test}", std::process::id()));
        // This fails if the folder is already there, so a test removes only what it made itself.
        fs::create_dir(&path)
            .unwrap_or_else(|error| panic!("the test cannot make {}: {error}", path.display()));
        Self { path }
    }

    pub(super) fn write(&self, name: impl AsRef<Path>, contents: &str) -> PathBuf {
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
