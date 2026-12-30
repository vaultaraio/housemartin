//! Only the command line knows which program and options to repeat in a hint.

use std::ffi::OsStr;
use std::path::Path;

use housemartin_core::PlanError;

use super::arguments::{
    DEFAULT_SOURCE, ProgramArguments, ServerOptions, SharedCommand, ToolArguments, ToolCommand,
};
use super::error::CommandLineError;
use crate::{FolderError, LockHolder, RunError};

/// A hint repeats the program name and the source and server options the person typed.
pub(super) struct Typed {
    program: String,
    source: String,
    server: String,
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
        let server = shared.and_then(server_for);
        let name = program
            .and_then(|path| Path::new(path).file_name())
            .unwrap_or_default();
        Self {
            program: quoted(&name.to_string_lossy()),
            source,
            server: server.map_or_else(String::new, server_options),
        }
    }

    pub(super) fn hint_after(&self, error: &CommandLineError) -> Option<Hint> {
        match error {
            CommandLineError::Run(error) => self.hint_for_run(error),
            CommandLineError::Folder(FolderError::FolderNotRead { .. }) => {
                Some(self.hint_for_folder())
            }
            _ => None,
        }
    }

    fn hint_for_run(&self, error: &RunError) -> Option<Hint> {
        match error {
            RunError::DownInterrupted {
                version_to_keep,
                error,
                ..
            } => match error.as_ref() {
                RunError::RequestFailed { .. } => {
                    Some(self.hint_for_down_preview(*version_to_keep))
                }
                cause => self.hint_for_run(cause),
            },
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
            }) => Some(self.hint_for_statement(*version, section.name(), *position)),
            RunError::Locked {
                holder,
                guarded: false,
                ..
            } => self.hint_for_lock(holder),
            RunError::Locked { guarded: true, .. } | RunError::LockNotReleased { .. } => {
                Some(Hint {
                    advice: "check the lock guard and follow the lock recovery steps in the README before proceeding",
                    commands: vec![format!(
                        "{} status{}{}",
                        self.program, self.source, self.server
                    )],
                })
            }
            RunError::LockLost {
                statement: Some(statement),
                ..
            } => Some(self.hint_for_statement(
                statement.version,
                statement.section.name(),
                statement.position,
            )),
            _ => None,
        }
    }

    fn hint_for_down_preview(&self, version_to_keep: u64) -> Hint {
        let options = format!("{}{}", self.source, self.server);
        Hint {
            advice: "check status and inspect the target for unconfirmed changes before reviewing a new plan",
            commands: vec![
                format!("{} status{options}", self.program),
                format!(
                    "{} down --to {version_to_keep} --dry-run{options}",
                    self.program
                ),
            ],
        }
    }

    /// A statement can still be running when a status shows it as waiting.
    pub(super) fn hint_for_statement(&self, version: u64, section: &str, position: u32) -> Hint {
        let command = self.resolve_command(version, section, position);
        Hint {
            advice: "check status and inspect the target. Make sure no run is active and the statement has stopped. If it still needs a resolution, record what happened",
            commands: vec![format!("{command} --ran"), format!("{command} --not-run")],
        }
    }

    /// A lock from an older runner has no ID to confirm.
    pub(super) fn hint_for_lock(&self, holder: &LockHolder) -> Option<Hint> {
        if holder.id.is_empty() {
            return None;
        }
        let since = quoted(&holder.since);
        Some(Hint {
            advice: "check status and make sure the run and its queries have stopped. Only clear the lock if it still matches",
            commands: vec![format!(
                "{} unlock --lock-id {} --since {since}{}{}",
                self.program,
                quoted(&holder.id),
                self.source,
                self.server
            )],
        })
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

fn server_for(command: &SharedCommand) -> Option<&ServerOptions> {
    match command {
        SharedCommand::Check => None,
        SharedCommand::Status(arguments) => Some(&arguments.server),
        SharedCommand::Up(arguments) => Some(&arguments.server),
        SharedCommand::Down(arguments) => Some(&arguments.server),
        SharedCommand::Resolve(arguments) => Some(&arguments.server),
        SharedCommand::Unlock(arguments) => Some(&arguments.server),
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
        };
        let name = || String::from("third");
        let query_id = || String::from("a-query");
        let database = || String::from("housemartin");
        let section = Section::Down;
        let answer = || RequestError {
            error_code: 0,
            message: "no answer came".into(),
        };
        let holder = || {
            Box::new(LockHolder {
                id: "id".into(),
                since: "2026-01-02 03:04:05.006".into(),
                ..LockHolder::default()
            })
        };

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
            guarded: false,
            database: database(),
            holder: holder(),
        };
        let not_released = RunError::LockNotReleased {
            database: database(),
            holder: holder(),
            error: answer(),
        };
        let differs = RunError::LockDiffers {
            database: database(),
            holder: holder(),
        };
        // The lock of this error is already cleared, so there is nothing to clear.
        let not_recorded = RunError::UnlockNotRecorded {
            database: database(),
            holder: holder(),
            error: Box::new(RunError::ServerNotAnswering { error: answer() }),
        };
        let lost = |statement| RunError::LockLost {
            database: database(),
            holder: holder(),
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

        let resolve = "hint: check status and inspect the target. Make sure no run is active and the statement has stopped. If it still needs a resolution, record what happened:
  housemartin resolve --migration 3 --section down --statement 2 --ran
  housemartin resolve --migration 3 --section down --statement 2 --not-run";
        let unlock = "hint: check status and make sure the run and its queries have stopped. Only clear the lock if it still matches:
  housemartin unlock --lock-id id --since '2026-01-02 03:04:05.006'";
        let inspect = "hint: check the lock guard and follow the lock recovery steps in the README before proceeding:
  housemartin status";
        let new = "hint: to make the folder and its first migration, run this command with a name of your own in place of `<name>`; to read another folder, give `--source <folder>`:
  housemartin new \"<name>\"";

        let cases = [
            (failed.into(), Some(resolve)),
            (not_written.into(), Some(resolve)),
            (waiting.into(), Some(resolve)),
            (not_parsed.into(), None),
            (locked.into(), Some(unlock)),
            (not_released.clone().into(), Some(inspect)),
            (
                RunError::DownInterrupted {
                    version_to_keep: 0,
                    reverted: vec![2, 1],
                    planned: 2,
                    error: Box::new(not_released),
                }
                .into(),
                Some(inspect),
            ),
            (differs.into(), None),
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
