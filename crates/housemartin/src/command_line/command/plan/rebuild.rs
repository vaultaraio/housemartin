//! `rebuild` reverts every migration and applies every one again, on a disposable target only.

use std::io::Write;

use crate::Source;
use crate::command_line::CommandLine;
use crate::command_line::arguments::RebuildArguments;
use crate::command_line::command::server::wait_for;
use crate::command_line::command::text::{outcome_text, server_text};
use crate::command_line::error::{CommandLineError, write_result};

pub(crate) fn rebuild(
    command_line: &CommandLine,
    arguments: &RebuildArguments,
    source: &Source,
    out: &mut dyn Write,
) -> Result<(), CommandLineError> {
    let (server, runner) = command_line.runner(&arguments.server, source.clone())?;
    let runner = runner.with_label(arguments.label.clone().unwrap_or_default());
    let (down, up) = wait_for(runner.rebuild())??;
    let down = outcome_text(&down, "revert", "reverted");
    let up = outcome_text(&up, "apply", "applied");
    write_result(out, format_args!("{}{down}{up}", server_text(&server)))
}
