//! Runs the command line in this process, on folders that the tests make for themselves.

mod check;
mod confirm;
mod down;
mod frame;
mod hint;
mod new;
mod resolve;
mod server;
mod status;
mod unlock;
mod up;

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use housemartin::__private::{CommandLine, Environment, Terminal};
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

/// A source folder whose settings name the ledger database `ledger`, with these migration files.
fn folder_with(test: &str, ledger: &str, files: &[(&str, String)]) -> TestFolder {
    let folder = TestFolder::new(test);
    folder.write(
        "housemartin.toml",
        &format!("ledger_database = \"{ledger}\"\n"),
    );
    for (name, text) in files {
        folder.write(name, text);
    }
    folder
}

/// What a person types to read the status of the server at `url` with the source of `folder`,
/// with any options after it.
fn status_of_folder(folder: &TestFolder, url: &str, options: &[&str]) -> Vec<OsString> {
    let mut arguments = vec![
        OsString::from("--source"),
        folder.path.clone().into_os_string(),
    ];
    arguments.extend(
        ["status", "--url", url]
            .iter()
            .chain(options)
            .map(OsString::from),
    );
    arguments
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
    run_words(command_line, arguments)
}

/// [`run`] for a test that gives the program's name itself, as the first word.
fn run_words<'a>(command_line: &CommandLine, arguments: impl Iterator<Item = &'a OsStr>) -> Ran {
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

/// The variables that a command line of a test reads, in place of those of the test process.
fn environment(variables: &[(&str, &str)]) -> Environment {
    Environment::Given(
        variables
            .iter()
            .map(|(name, value)| ((*name).to_owned(), OsString::from(value)))
            .collect(),
    )
}

/// Stands in for a question whose answer is shown, where a test expects none.
fn no_shown_question(question: &str) -> io::Result<String> {
    Err(io::Error::other(format!(
        "the test expects no question that is shown: {question}"
    )))
}

/// Standard input that is not a terminal, so that no question is asked.
const NO_TERMINAL: Terminal = Terminal {
    is_interactive: || false,
    ask: no_shown_question,
    ask_hidden: |question| Err(io::Error::other(format!("no one can answer {question}"))),
};

/// Gives a command line that reads no variable and no terminal of the test process.
fn isolated(command_line: CommandLine) -> CommandLine {
    command_line
        .with_environment(Environment::Given(BTreeMap::new()))
        .with_terminal(NO_TERMINAL)
}

/// The standalone tool.
fn tool() -> CommandLine {
    isolated(CommandLine::with_source_folder(BUILD))
}

/// A program with the sample source of this package built in.
fn program() -> CommandLine {
    program_of(sample_source())
}

/// A program with a source that a test made.
fn program_of(source: Source) -> CommandLine {
    isolated(CommandLine::with_built_in_source(source, BUILD))
}

/// The address that a test gives for the server of the tests. It ends with a slash, so that it
/// never equals the default address, also where the server of the tests is at that address.
fn server_url() -> String {
    format!("http://{}/", crate::server::address())
}

/// Runs a command line from inside a test that has an async runtime, which a command cannot be run
/// from directly, because it makes a runtime of its own.
async fn run_apart<A>(command_line: CommandLine, arguments: &[A]) -> Ran
where
    A: AsRef<OsStr>,
{
    let arguments: Vec<OsString> = arguments
        .iter()
        .map(|argument| argument.as_ref().to_owned())
        .collect();
    tokio::task::spawn_blocking(move || run(&command_line, &arguments))
        .await
        .unwrap_or_else(|error| panic!("the command line panicked: {error}"))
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
