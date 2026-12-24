//! `up` applies the pending migrations and says which ones.

use std::io::Write;

use super::server::wait_for;
use super::text::{outcome_text, plan_text, server_text};
use crate::command_line::CommandLine;
use crate::command_line::arguments::UpArguments;
use crate::command_line::error::{CommandLineError, write_result};
use crate::{Section, Source};

pub(super) fn up(
    command_line: &CommandLine,
    arguments: &UpArguments,
    source: &Source,
    out: &mut dyn Write,
) -> Result<(), CommandLineError> {
    let (server, runner) = command_line.runner(&arguments.server, source.clone())?;
    let runner = runner.with_label(arguments.label.clone().unwrap_or_default());
    let command = arguments.command();
    let text = if arguments.dry_run {
        let plan = wait_for(runner.dry_run_up(command))??;
        plan_text(&plan, Section::Up, arguments.dry_run)
    } else {
        let applied = wait_for(runner.up(command))??;
        outcome_text(&applied, Section::Up)
    };
    write_result(out, format_args!("{}{text}", server_text(&server)))
}
