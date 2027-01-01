//! Runs the command line in this process, on folders that the tests make for themselves.

mod adopt;
mod confirm;
mod down;
mod frame;
mod hint;
mod history;
mod resolve;
mod server;
mod source;
mod status;
mod unlock;
mod up;

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::path::Path;
use std::process::ExitCode;

use housemartin::__private::{CommandLine, Environment, Terminal};
use housemartin::Source;

use super::target::Target;
use super::test_folder::TestFolder;

/// The build that the command lines of these tests record, unlike any real version.
const BUILD: &str = "sample 1.4.2";

/// The text of a sound migration.
const SOUND: &str = "SELECT 1;\n-- housemartin:irreversible\n";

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

/// The statement that creates the table of this name in the data database.
fn create_table(target: &Target, table: &str) -> String {
    format!(
        "CREATE TABLE {}.{table} (id UInt64) ENGINE = MergeTree ORDER BY id",
        target.data
    )
}

/// A migration that creates the table of this name and drops it in its down.
fn table_with_a_down(target: &Target, table: &str) -> String {
    format!(
        "{};\n-- housemartin:down\nDROP TABLE {}.{table};\n",
        create_table(target, table),
        target.data
    )
}

/// The migrations `first` and `second`, each of which creates the table of its name.
fn two_tables(target: &Target) -> [(&'static str, String); 2] {
    [
        ("0001_first.sql", table_with_a_down(target, "first")),
        ("0002_second.sql", table_with_a_down(target, "second")),
    ]
}

/// What a person types to run `command` with these options on the server of the tests.
fn typed(command: &str, options: &[&str]) -> Vec<OsString> {
    let url = server_url();
    [command, "--url", &url]
        .iter()
        .chain(options)
        .map(OsString::from)
        .collect()
}

/// [`typed`] for the standalone tool, with the source of `folder`.
fn typed_with_folder(folder: &TestFolder, command: &str, options: &[&str]) -> Vec<OsString> {
    let mut arguments = vec![
        OsString::from("--source"),
        folder.path.clone().into_os_string(),
    ];
    arguments.extend(typed(command, options));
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

/// Checks the status and everything that the command wrote.
#[track_caller]
fn ran_as(ran: &Ran, status: ExitCode, out: &str, err: &str) {
    assert_eq!(ran.err, err);
    assert_eq!(ran.out, out);
    assert_eq!(ran.status, status);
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

/// A terminal with a person at it, who answers a question that is shown with `ask`.
fn person(ask: fn(&str) -> io::Result<String>) -> Terminal {
    Terminal {
        is_interactive: || true,
        ask,
        ask_hidden: |question| Err(io::Error::other(question.to_owned())),
    }
}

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

/// A standard output that refuses every write: a file of `folder` that is open for reading only.
fn refusing_output(folder: &TestFolder) -> File {
    let path = folder.write("out", "");
    File::open(&path)
        .unwrap_or_else(|error| panic!("the test cannot open {}: {error}", path.display()))
}

/// [`run_apart`] for the standalone tool when its standard output refuses every write. Gives the
/// status and what the tool wrote on standard error.
async fn run_apart_refusing_output(
    folder: &TestFolder,
    arguments: Vec<OsString>,
) -> (ExitCode, String) {
    let mut out = refusing_output(folder);
    tokio::task::spawn_blocking(move || {
        let mut err = Vec::new();
        let arguments = std::iter::once(OsStr::new("housemartin"))
            .chain(arguments.iter().map(OsString::as_os_str));
        let status = tool().run(arguments, &mut out, &mut err);
        (status, String::from_utf8_lossy(&err).into_owned())
    })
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
