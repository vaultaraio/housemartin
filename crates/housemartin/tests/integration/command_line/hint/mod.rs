//! The hint after an error: the commands that it gives, how they are written and that they work.
//! This file holds what the tests of more than one file share: the hints that they expect, a source
//! whose second statement fails, and a person at a terminal who must not be asked.

mod failed_statement;
mod folder;
mod lock;
mod statement;

use std::ffi::OsString;

use housemartin::__private::{CommandLine, Terminal};

use super::{Ran, TestFolder, person, run_words, server_url};
use crate::run::into_a_missing_table;
use crate::target::Target;

/// One migration whose second statement passes the parse check and fails when it runs.
fn second_statement_fails(target: &Target) -> [(&'static str, String); 1] {
    let fails = into_a_missing_table(target);
    let sql = format!("SELECT 1;\n{fails};\n-- housemartin:irreversible\n");
    [("0001_first.sql", sql)]
}

/// A person at a terminal who must not be asked.
fn person_who_is_not_asked() -> Terminal {
    person(|asked| panic!("the test expects no question: {asked}"))
}

/// A value as a hint writes it. A test folder can lie below a path that holds a space, so a test
/// does not assume that its path stays as it is.
pub(super) fn as_written(value: &str) -> String {
    let stays =
        |character: char| character.is_ascii_alphanumeric() || "_./:-@%+,=".contains(character);
    if !value.is_empty() && value.chars().all(stays) {
        value.to_owned()
    } else {
        format!("'{}'", value.replace('\'', r"'\''"))
    }
}

pub(super) fn status_hint(program: &str, options: &str) -> String {
    format!(
        "hint: check status and inspect the target. Make sure no run is active and the statement has stopped. Review the current attempt before resolving:\n  {program} status{options}\n"
    )
}

/// The hint that gives the two commands which resolve a statement. `options` is what a command
/// repeats of what was typed, each option after a space.
pub(super) fn resolve_hint(
    program: &str,
    statement: (u64, &str, u32, &str),
    options: &str,
) -> String {
    format!(
        "hint: check status and inspect the target. Make sure no run is active and the statement has stopped. If it still needs a resolution, record what happened:\n{}",
        resolve_commands(program, statement, options)
    )
}

/// The hint under a failed statement that the server answered, with the same two commands.
pub(super) fn failed_statement_hint(
    program: &str,
    statement: (u64, &str, u32, &str),
    options: &str,
) -> String {
    format!(
        "hint: if the statement could have changed something before it failed, or left work running, check the target first. Then record whether it ran:\n{}",
        resolve_commands(program, statement, options)
    )
}

fn resolve_commands(
    program: &str,
    (version, section, position, revision): (u64, &str, u32, &str),
    options: &str,
) -> String {
    let command = format!(
        "  {program} resolve --migration {version} --section {section} --statement {position} --at {revision}{options}"
    );
    format!("{command} --not-run\n{command} --ran\n")
}

/// The hint that gives the command which clears the lock that was taken at `since`.
pub(super) fn unlock_hint(program: &str, since: &str, options: &str) -> String {
    format!(
        "hint: check status and make sure the run and its queries have stopped. Only clear the lock if it still matches:\n\
         \x20 {program} unlock --lock-id {} --since {}{options}\n",
        crate::target::holder_by_hand().id,
        as_written(since)
    )
}

/// A hint as the text of a status shows it, each line after `indent`.
pub(super) fn indented(hint: &str, indent: &str) -> String {
    hint.lines()
        .map(|line| format!("{indent}{line}\n"))
        .collect()
}

/// The option `--url` with the address of the server of the tests, as a command repeats it.
pub(super) fn url_option() -> String {
    format!(" --url {}", as_written(&server_url()))
}

/// What a command repeats when only the source folder and that address were typed.
pub(super) fn source_and_url(folder: &TestFolder) -> String {
    let source = as_written(&folder.path.to_string_lossy());
    format!(" --source {source}{}", url_option())
}

/// Runs a command line whose first word is the name that the program was started with.
async fn run_named(command_line: CommandLine, words: &[&str]) -> Ran {
    let words: Vec<OsString> = words.iter().map(OsString::from).collect();
    tokio::task::spawn_blocking(move || {
        run_words(&command_line, words.iter().map(OsString::as_os_str))
    })
    .await
    .unwrap_or_else(|error| panic!("the command line panicked: {error}"))
}

/// The hint that names the command which makes a missing source folder.
pub(super) fn new_hint(source: &str) -> String {
    format!(
        "hint: to make the folder and its first migration, run this command with a name of your own in place of `<name>`; to read another folder, give `--source <folder>`:\n\
         \x20 housemartin new \"<name>\"{source}\n"
    )
}
