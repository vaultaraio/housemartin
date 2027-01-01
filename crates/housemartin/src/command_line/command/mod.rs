//! The commands, one file for each, and what they share: the server, the question before a change
//! and the common text. This file runs each one but `new`, which only the standalone tool has.

mod adopt;
mod check;
mod confirm;
mod down;
mod history;
mod new;
mod resolve;
mod server;
mod status;
mod text;
mod unlock;
mod up;

use std::io::Write;

use super::CommandLine;
use super::arguments::SharedCommand;
use super::error::CommandLineError;
use super::hint::Typed;
use crate::Source;

pub(super) use self::new::new_migration;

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
            SharedCommand::Check => check::check(source, out),
            SharedCommand::Status(arguments) => {
                let asked = status::Asked {
                    arguments,
                    source,
                    typed,
                };
                status::status(self, asked, out)
            }
            SharedCommand::History(arguments) => history::history(self, arguments, source, out),
            SharedCommand::Up(arguments) => up::up(self, arguments, source, out),
            SharedCommand::Down(arguments) => down::down(self, arguments, source, out),
            SharedCommand::Adopt(arguments) => adopt::adopt(self, arguments, source, out),
            SharedCommand::Resolve(arguments) => resolve::resolve(self, arguments, source, out),
            SharedCommand::Unlock(arguments) => unlock::unlock(self, arguments, source, out),
        }
    }
}
