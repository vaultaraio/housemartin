//! The commands, one file for each, and what they share: the server, the question before a change
//! and the common text. This file runs each one but `new`, which only the standalone tool has.

mod confirm;
mod history;
mod mark;
mod plan;
mod resolve;
mod server;
mod source;
mod status;
mod text;
mod unlock;

use std::io::Write;

use super::CommandLine;
use super::arguments::SharedCommand;
use super::error::CommandLineError;
use super::hint::Typed;
use crate::Source;

pub(super) use self::source::new_migration;

impl CommandLine {
    /// Runs a command that both the standalone tool and a program with a built-in source have.
    pub(super) fn run_shared(
        &self,
        command: &SharedCommand,
        source: &Source,
        typed: &Typed,
        out: &mut dyn Write,
    ) -> Result<(), CommandLineError> {
        match command {
            SharedCommand::Check => source::check(source, out),
            SharedCommand::Status(arguments) => {
                let asked = status::Asked {
                    arguments,
                    source,
                    typed,
                };
                status::status(self, asked, out)
            }
            SharedCommand::History(arguments) => history::history(self, arguments, source, out),
            SharedCommand::Up(arguments) => plan::up(self, arguments, source, out),
            SharedCommand::Down(arguments) => plan::down(self, arguments, source, out),
            SharedCommand::Adopt(arguments) => plan::adopt(self, arguments, source, out),
            SharedCommand::Resolve(arguments) => resolve::resolve(self, arguments, source, out),
            SharedCommand::Unlock(arguments) => unlock::unlock(self, arguments, source, out),
            SharedCommand::Mark(arguments) => mark::mark(self, arguments, source, out),
            SharedCommand::Rebuild(arguments) => plan::rebuild(self, arguments, source, out),
        }
    }
}
