//! Runs the command line in this process, on folders that the tests make for themselves.

mod check;
mod frame;
mod new;

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use housemartin::__private::CommandLine;
use housemartin::Source;

/// The build that the command lines of these tests record, unlike any real version.
const BUILD: &str = "sample 1.4.2";

/// The text of a sound migration.
const SOUND: &str = "SELECT 1;\n-- housemartin:irreversible\n";

/// A folder of one test, removed with all that is in it when the test ends, also when it fails.
// SMELL: the tests of `read_folder` and the tests of the standalone tool each hold the same code,
// so a fix must be made three times. One test folder that they all use would do.
struct TestFolder {
    path: PathBuf,
}

impl TestFolder {
    fn new(test: &str) -> Self {
        let path = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("command-line-{}-{test}", std::process::id()));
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

/// What one use of the command line left behind.
struct Ran {
    status: ExitCode,
    out: String,
    err: String,
}

/// Runs a command line with what a person would type after the program's name.
fn run<A: AsRef<OsStr>>(command_line: &CommandLine, arguments: &[A]) -> Ran {
    let arguments =
        std::iter::once(OsStr::new("housemartin")).chain(arguments.iter().map(AsRef::as_ref));
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = command_line.run(arguments, &mut out, &mut err);
    let text = |bytes| {
        String::from_utf8(bytes).unwrap_or_else(|error| {
            panic!("the command line wrote bytes that are not UTF-8: {error}")
        })
    };
    Ran {
        status,
        out: text(out),
        err: text(err),
    }
}

/// The standalone tool.
fn tool() -> CommandLine {
    CommandLine::with_source_folder(BUILD)
}

/// A program with the sample source of this package built in.
fn program() -> CommandLine {
    CommandLine::with_built_in_source(sample_source(), BUILD)
}

fn sample_source() -> Source {
    housemartin::source!("migrations")
}

/// Runs the standalone tool on a source folder, named by `--source`.
fn tool_in(folder: &Path, arguments: &[&str]) -> Ran {
    let mut all = vec![OsStr::new("--source"), folder.as_os_str()];
    all.extend(arguments.iter().map(OsStr::new));
    run(&tool(), &all)
}
