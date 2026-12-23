//! The question that a command asks before it changes a target, so that a command typed by mistake
//! changes nothing.

use super::CommandLine;
use super::error::CommandLineError;
use super::server::Server;

impl CommandLine {
    /// Asks whether to go on, before a command changes the target at `server`. `action` completes
    /// the words "This will", such as `revert 2 migrations`. `has_agreed` is true when an option
    /// already said yes, and then nothing is asked.
    pub(super) fn confirm(
        &self,
        server: &Server,
        action: &str,
        has_agreed: bool,
    ) -> Result<(), CommandLineError> {
        if has_agreed {
            return Ok(());
        }
        if !(self.terminal.is_interactive)() {
            return Err(CommandLineError::ConfirmationNeeded);
        }
        let question = format!(
            "This will {action} on the server at {}. Type yes to go on, or anything else to stop: ",
            server.url
        );
        match (self.terminal.ask)(&question) {
            Ok(answer) if answer == "yes" => Ok(()),
            answer => Err(CommandLineError::NotConfirmed { answer }),
        }
    }
}
