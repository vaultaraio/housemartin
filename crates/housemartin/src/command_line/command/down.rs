//! `down` can destroy data, so it shows what it would revert, with the statements of each stored
//! down, and asks before it reverts.

use std::io::Write;

use super::server::wait_for;
use super::text::{counted, outcome_text, plan_text, server_text};
use crate::command_line::CommandLine;
use crate::command_line::arguments::DownArguments;
use crate::command_line::error::{CommandLineError, write_result};
use crate::{Section, Source};

pub(super) fn down(
    command_line: &CommandLine,
    arguments: &DownArguments,
    source: &Source,
    out: &mut dyn Write,
) -> Result<(), CommandLineError> {
    let (server, runner) = command_line.runner(&arguments.server, source.clone())?;
    let runner = runner.with_label(arguments.label.clone().unwrap_or_default());
    let command = arguments.command();
    let plan = wait_for(runner.dry_run_down(command))??;
    let shown = plan_text(&plan, Section::Down, arguments.dry_run);
    write_result(out, format_args!("{}{shown}", server_text(&server)))?;
    if arguments.dry_run || plan.migrations().is_empty() {
        return Ok(());
    }
    let action = format!("revert {}", counted(plan.migrations().len()));
    command_line.confirm(&server, &action, "--yes", arguments.yes)?;
    // The run makes its own plan under the lock, so what it reverted can differ from the plan that
    // was shown.
    let reverted = wait_for(runner.down(command))??;
    write_result(
        out,
        format_args!("{}", outcome_text(&reverted, Section::Down)),
    )
}
