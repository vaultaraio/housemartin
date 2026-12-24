//! The hint: what to check and which command to type after an error, or about a line of a status.
//! The command line writes it and not the library, because only the command line knows the
//! program's name and the options that were typed.

use std::ffi::OsStr;
use std::path::Path;

use housemartin_core::{PlanError, Section};

use super::arguments::{
    DEFAULT_SOURCE, ProgramArguments, ServerOptions, SharedCommand, ToolArguments, ToolCommand,
};
use super::error::CommandLineError;
use crate::{FolderError, LockHolder, RunError};

/// What a hint takes from what a person typed: the program's name, the option that named the
/// source folder, the options that named the server and whether the command was `down`.
pub(super) struct Typed {
    program: String,
    source: String,
    server: String,
    is_down: bool,
}

impl Typed {
    /// Takes it from a command of the standalone tool. `program` is the first argument of the
    /// process.
    pub(super) fn by_tool(program: Option<&OsStr>, typed: &ToolArguments) -> Self {
        // The parser fills in the default, so a folder that equals it counts as not typed.
        let source = if typed.source == Path::new(DEFAULT_SOURCE) {
            String::new()
        } else {
            format!(" --source {}", quoted(&typed.source.to_string_lossy()))
        };
        let shared = match &typed.command {
            ToolCommand::New { .. } => None,
            ToolCommand::Shared(command) => Some(command),
        };
        Self::new(program, source, shared)
    }

    /// Takes it from a command of a program with a built-in source.
    pub(super) fn by_program(program: Option<&OsStr>, typed: &ProgramArguments) -> Self {
        Self::new(program, String::new(), Some(&typed.command))
    }

    fn new(program: Option<&OsStr>, source: String, shared: Option<&SharedCommand>) -> Self {
        let (server, is_down) = shared.map_or((None, false), server_and_down);
        let name = program
            .and_then(|path| Path::new(path).file_name())
            .unwrap_or_default();
        Self {
            program: quoted(&name.to_string_lossy()),
            source,
            server: server.map_or_else(String::new, server_options),
            is_down,
        }
    }

    /// The hint after this error, or `None` for an error that has none.
    pub(super) fn hint_after(&self, error: &CommandLineError) -> Option<Hint> {
        match error {
            CommandLineError::Run(
                RunError::StatementFailed {
                    version,
                    section,
                    position,
                    ..
                }
                | RunError::OutcomeNotWritten {
                    version,
                    section,
                    position,
                    ..
                }
                | RunError::Plan(PlanError::StatementWaitingForAPerson {
                    version,
                    section,
                    position,
                }),
            ) => Some(self.hint_for_statement(*version, section.name(), *position)),
            // Every statement that a down checks is of a stored down. An up checks the down of a
            // file, and there the way out is to correct the file, which the message says.
            CommandLineError::Run(RunError::StatementNotParsed {
                version,
                section: Section::Down,
                position,
                ..
            }) if self.is_down => Some(self.hint_for_stored_down(*version, *position)),
            CommandLineError::Run(
                RunError::Locked { holder, .. }
                | RunError::LockDiffers { holder, .. }
                | RunError::LockNotReleased { holder, .. },
            ) => Some(self.hint_for_lock(holder)),
            CommandLineError::Folder(FolderError::FolderNotRead { .. }) => {
                Some(self.hint_for_folder())
            }
            CommandLineError::Run(RunError::LockLost {
                statement: Some(statement),
                ..
            }) => Some(self.hint_for_statement(
                statement.version,
                statement.section.name(),
                statement.position,
            )),
            _ => None,
        }
    }

    /// The hint for a statement that a person must resolve. `section` is `up` or `down`.
    pub(super) fn hint_for_statement(&self, version: u64, section: &str, position: u32) -> Hint {
        let command = self.resolve_command(version, section, position);
        Hint {
            advice: "check on the target whether the statement ran, then record it with one of these commands",
            commands: vec![format!("{command} --ran"), format!("{command} --not-run")],
        }
    }

    /// The hint for a lock that is held, which a person names by its time.
    pub(super) fn hint_for_lock(&self, holder: &LockHolder) -> Hint {
        let since = quoted(&holder.since);
        Hint {
            advice: "make sure first that no run is alive, then clear the lock",
            commands: vec![format!(
                "{} unlock --since {since}{}{}",
                self.program, self.source, self.server
            )],
        }
    }

    /// The hint for a statement of a stored down that cannot run, because the server cannot parse
    /// it.
    fn hint_for_stored_down(&self, version: u64, position: u32) -> Hint {
        let command = self.resolve_command(version, Section::Down.name(), position);
        Hint {
            advice: "a statement of a stored down cannot be corrected, so revert it by hand on the target, then record that it ran",
            commands: vec![format!("{command} --ran")],
        }
    }

    /// The command that resolves a statement, up to the flag that gives the resolution.
    fn resolve_command(&self, version: u64, section: &str, position: u32) -> String {
        format!(
            "{} resolve --migration {version} --section {section} --statement {position}{}{}",
            self.program, self.source, self.server
        )
    }

    /// The hint for a source folder that cannot be listed.
    fn hint_for_folder(&self) -> Hint {
        // No option for the server is repeated, because `new` takes none. The address was also not
        // checked yet, so it could hold a password.
        Hint {
            advice: "to make the folder and its first migration, run this command with a name of your own in place of `<name>`; to read another folder, give `--source <folder>`",
            commands: vec![format!("{} new \"<name>\"{}", self.program, self.source)],
        }
    }
}

/// What to do next: what to check first, and each command to type.
pub(super) struct Hint {
    advice: &'static str,
    commands: Vec<String>,
}

impl Hint {
    /// The lines of the hint, without line ends.
    pub(super) fn lines(&self) -> Vec<String> {
        let first = format!("hint: {}:", self.advice);
        let commands = self.commands.iter().map(|command| format!("  {command}"));
        std::iter::once(first).chain(commands).collect()
    }
}

/// The options for the server of a command, and whether the command is `down`.
fn server_and_down(command: &SharedCommand) -> (Option<&ServerOptions>, bool) {
    match command {
        SharedCommand::Check => (None, false),
        SharedCommand::Status(arguments) => (Some(&arguments.server), false),
        SharedCommand::Up(arguments) => (Some(&arguments.server), false),
        SharedCommand::Down(arguments) => (Some(&arguments.server), true),
        SharedCommand::Resolve(arguments) => (Some(&arguments.server), false),
        SharedCommand::Unlock(arguments) => (Some(&arguments.server), false),
    }
}

/// The options that were typed, each after a space, in one fixed order. A value that came from a
/// variable is not here, so no hint repeats one.
fn server_options(options: &ServerOptions) -> String {
    let ServerOptions {
        url,
        user,
        database,
        ask_password,
    } = options;
    let mut text = String::new();
    for (option, value) in [("--url", url), ("--user", user), ("--database", database)] {
        if let Some(value) = value {
            text.push_str(&format!(" {option} {}", quoted(value)));
        }
    }
    if *ask_password {
        text.push_str(" --ask-password");
    }
    text
}

/// The value as a POSIX shell reads it back as one word.
fn quoted(value: &str) -> String {
    let stays =
        |character: char| character.is_ascii_alphanumeric() || "_./:-@%+,=".contains(character);
    if !value.is_empty() && value.chars().all(stays) {
        value.to_owned()
    } else {
        // A single quote cannot stand inside single quotes, so the quoted text ends before it and
        // starts again after it.
        format!("'{}'", value.replace('\'', r"'\''"))
    }
}

#[cfg(test)]
mod tests {
    use housemartin_core::{PlanError, Section};

    use super::Typed;
    use crate::{FolderError, LockHolder, RequestError, RunError, StatementWithNoOutcome};

    // This test is inline because a test of the command line cannot cause each of these errors and
    // know its whole message before the run. It holds every error that has a hint, because the
    // coverage measure does not add up what inline tests and other tests reach in one function.
    #[test]
    fn each_error_that_has_a_hint_gets_its_own() {
        let typed = Typed {
            program: "housemartin".into(),
            source: String::new(),
            server: String::new(),
            is_down: true,
        };
        let name = || String::from("third");
        let query_id = || String::from("a-query");
        let database = || String::from("housemartin");
        let section = Section::Down;
        let answer = || RequestError {
            error_code: 0,
            message: "no answer came".into(),
        };
        let holder = |since: &str| {
            Box::new(LockHolder {
                since: since.into(),
                ..LockHolder::default()
            })
        };
        let since = "2026-01-02 03:04:05.006";

        let failed = RunError::StatementFailed {
            version: 3,
            name: name(),
            section,
            position: 2,
            query_id: query_id(),
            answer: answer(),
        };
        let not_written = RunError::OutcomeNotWritten {
            version: 3,
            name: name(),
            section,
            position: 2,
            query_id: query_id(),
            answer: None,
            error: answer(),
        };
        let waiting = RunError::Plan(PlanError::StatementWaitingForAPerson {
            version: 3,
            section,
            position: 2,
        });
        let not_parsed = RunError::StatementNotParsed {
            version: 3,
            name: name(),
            section,
            position: 2,
            answer: answer(),
            answer_without_data: None,
        };
        let locked = RunError::Locked {
            database: database(),
            holder: holder(since),
        };
        let not_released = RunError::LockNotReleased {
            database: database(),
            holder: holder(since),
            error: answer(),
        };
        // A lock whose comment is not the JSON object has no time.
        let differs = RunError::LockDiffers {
            database: database(),
            holder: holder(""),
        };
        // The lock of this error is already cleared, so there is nothing to clear.
        let not_recorded = RunError::UnlockNotRecorded {
            database: database(),
            holder: holder(since),
            error: Box::new(RunError::ServerNotAnswering { error: answer() }),
        };
        let lost = |statement| RunError::LockLost {
            database: database(),
            holder: holder(since),
            found: None,
            statement,
        };
        let lost_with_statement = lost(Some(Box::new(StatementWithNoOutcome {
            version: 3,
            name: name(),
            section,
            position: 2,
            query_id: query_id(),
            answer: None,
        })));
        let folder = FolderError::FolderNotRead {
            path: "no-folder".into(),
            error: std::io::ErrorKind::NotFound.into(),
        };

        let resolve = "hint: check on the target whether the statement ran, then record it with one of these commands:
  housemartin resolve --migration 3 --section down --statement 2 --ran
  housemartin resolve --migration 3 --section down --statement 2 --not-run";
        let stored_down = "hint: a statement of a stored down cannot be corrected, so revert it by hand on the target, then record that it ran:
  housemartin resolve --migration 3 --section down --statement 2 --ran";
        let unlock = "hint: make sure first that no run is alive, then clear the lock:
  housemartin unlock --since '2026-01-02 03:04:05.006'";
        let unlock_with_no_time = "hint: make sure first that no run is alive, then clear the lock:
  housemartin unlock --since ''";
        let new = "hint: to make the folder and its first migration, run this command with a name of your own in place of `<name>`; to read another folder, give `--source <folder>`:
  housemartin new \"<name>\"";

        let cases = [
            (failed.into(), Some(resolve)),
            (not_written.into(), Some(resolve)),
            (waiting.into(), Some(resolve)),
            (not_parsed.into(), Some(stored_down)),
            (locked.into(), Some(unlock)),
            (not_released.into(), Some(unlock)),
            (differs.into(), Some(unlock_with_no_time)),
            (not_recorded.into(), None),
            (folder.into(), Some(new)),
            (lost_with_statement.into(), Some(resolve)),
            (lost(None).into(), None),
        ];
        for (error, expected) in cases {
            let hint = typed.hint_after(&error).map(|hint| hint.lines().join("\n"));
            assert_eq!(hint.as_deref(), expected, "{error}");
        }
    }
}
