//! The command line: the commands that a person types, given to the standalone tool and to a
//! program with a built-in source, so that the two are one implementation.

mod arguments;
mod check;
mod confirm;
mod down;
mod environment;
mod error;
mod new;
mod resolve;
mod server;
mod status;
mod terminal;
mod unlock;
mod up;

use std::ffi::OsString;
use std::io::{self, Write};
use std::process::ExitCode;

use self::arguments::{SharedCommand, ToolCommand};
use self::error::{CommandLineError, report, write_result};
use crate::{Source, read_folder};

pub use self::environment::Environment;
pub use self::terminal::Terminal;

const WRONG_USAGE_STATUS: u8 = 2;

/// The command line of one program. It is not part of the interface: `command_line!` and the
/// standalone tool call it, and tests run it in their own process.
#[derive(Debug)]
pub struct CommandLine {
    build: String,
    source: ProgramSource,
    environment: Environment,
    terminal: Terminal,
}

#[derive(Debug)]
enum ProgramSource {
    BuiltIn(Source),
    Folder,
}

impl CommandLine {
    /// The command line of a program that holds its source. `build` names the program.
    #[must_use]
    pub fn with_built_in_source(source: Source, build: impl Into<String>) -> Self {
        Self {
            build: build.into(),
            source: ProgramSource::BuiltIn(source),
            environment: Environment::OfProcess,
            terminal: Terminal::of_process(),
        }
    }

    /// The command line of the standalone tool, which reads its source from the folder that
    /// `--source` names. `build` names the tool.
    #[must_use]
    pub fn with_source_folder(build: impl Into<String>) -> Self {
        Self {
            build: build.into(),
            source: ProgramSource::Folder,
            environment: Environment::OfProcess,
            terminal: Terminal::of_process(),
        }
    }

    /// Reads the variables from `environment` in place of the environment of this process.
    #[must_use]
    pub fn with_environment(mut self, environment: Environment) -> Self {
        self.environment = environment;
        self
    }

    /// Uses `terminal` in place of the terminal of this process.
    #[must_use]
    pub fn with_terminal(mut self, terminal: Terminal) -> Self {
        self.terminal = terminal;
        self
    }

    /// Does what `arguments` ask for, the first of them being the program's name. A result goes to
    /// `out` and an error to `err`. The status is 0 when that was done, 1 when it was refused or
    /// failed and 2 when the arguments are wrong.
    #[must_use = "the status says how the program must end: return it from `main`"]
    pub fn run<I, T>(&self, arguments: I, out: &mut dyn Write, err: &mut dyn Write) -> ExitCode
    where
        I: IntoIterator<Item = T>,
        T: Into<OsString>,
    {
        let arguments = arguments.into_iter().map(Into::into).collect();
        self.answer(arguments, out, err)
            .unwrap_or_else(|error| report(&error, err))
    }

    /// [`CommandLine::run`] with the arguments and the streams of this process.
    #[must_use = "the status is how this process must end: return it from `main`"]
    pub fn run_as_process(&self) -> ExitCode {
        // The streams are not locked for the whole run: another thread that writes to one of them,
        // for example the message of a panic, would wait until the run ends.
        self.run(std::env::args_os(), &mut io::stdout(), &mut io::stderr())
    }

    fn answer(
        &self,
        arguments: Vec<OsString>,
        out: &mut dyn Write,
        err: &mut dyn Write,
    ) -> Result<ExitCode, CommandLineError> {
        match &self.source {
            ProgramSource::BuiltIn(source) => match arguments::parse_program(arguments) {
                Ok(typed) => self.run_shared(&typed.command, source, out)?,
                Err(refusal) => return self.answer_parser(&refusal, out, err),
            },
            ProgramSource::Folder => match arguments::parse_tool(arguments) {
                Ok(typed) => match typed.command {
                    ToolCommand::New { name } => new::new_migration(&typed.source, &name, out)?,
                    ToolCommand::Shared(command) => {
                        self.run_shared(&command, &read_folder(&typed.source)?, out)?;
                    }
                },
                Err(refusal) => return self.answer_parser(&refusal, out, err),
            },
        }
        Ok(ExitCode::SUCCESS)
    }

    /// Writes what the parser has to say when no command is to be run: help, the version or what
    /// was typed wrong.
    fn answer_parser(
        &self,
        refusal: &clap::Error,
        out: &mut dyn Write,
        err: &mut dyn Write,
    ) -> Result<ExitCode, CommandLineError> {
        // The parser would print the name and version of this library, not the build of the program.
        if refusal.kind() == clap::error::ErrorKind::DisplayVersion {
            write_result(out, format_args!("{}\n", self.build))?;
        } else if refusal.use_stderr() {
            // If standard error cannot be written, only the status is left to tell.
            write!(err, "{}", refusal.render()).ok();
            return Ok(ExitCode::from(WRONG_USAGE_STATUS));
        } else {
            write_result(out, format_args!("{}", refusal.render()))?;
        }
        Ok(ExitCode::SUCCESS)
    }

    /// Runs a command that both the standalone tool and a program with a built-in source have.
    fn run_shared(
        &self,
        command: &SharedCommand,
        source: &Source,
        out: &mut dyn Write,
    ) -> Result<(), CommandLineError> {
        match command {
            SharedCommand::Check => check::check(source, out),
            SharedCommand::Status(arguments) => status::status(self, arguments, source, out),
            SharedCommand::Up(arguments) => up::up(self, arguments, source, out),
            SharedCommand::Down(arguments) => down::down(self, arguments, source, out),
            SharedCommand::Resolve(arguments) => resolve::resolve(self, arguments, source, out),
            SharedCommand::Unlock(arguments) => unlock::unlock(self, arguments, source, out),
        }
    }
}
