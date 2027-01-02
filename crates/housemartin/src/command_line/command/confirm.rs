//! The question that a command asks before it changes a target, so that a command typed by mistake
//! changes nothing.

use super::server::Server;
use crate::command_line::CommandLine;
use crate::command_line::error::CommandLineError;

impl CommandLine {
    /// Asks whether to go on, before a command changes the target at `server`. `action` completes
    /// the words "This will", such as `revert 2 migrations`. `option` is what a person can type to
    /// go on with no question, such as `--yes`, and an error names it. `has_agreed` is true when
    /// that option was typed or `down` found the target disposable, and then nothing is asked.
    pub(super) fn confirm(
        &self,
        server: &Server,
        action: &str,
        option: &str,
        has_agreed: bool,
    ) -> Result<(), CommandLineError> {
        if has_agreed {
            return Ok(());
        }
        if !(self.terminal.is_interactive)() {
            return Err(CommandLineError::ConfirmationNeeded {
                option: option.to_owned(),
            });
        }
        let question = format!(
            "This will {action} on the server at {}. Type yes to go on, or anything else to stop: ",
            server.url
        );
        match (self.terminal.ask)(&question) {
            Ok(answer) if answer == "yes" => Ok(()),
            answer => Err(CommandLineError::NotConfirmed {
                answer,
                option: option.to_owned(),
            }),
        }
    }
}
