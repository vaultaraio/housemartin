//! `down` can destroy data, so it shows what it would revert, with the statements of each stored
//! down, and asks before it reverts, unless the target is marked disposable.

use std::io::Write;

use crate::command_line::CommandLine;
use crate::command_line::arguments::DownArguments;
use crate::command_line::command::server::wait_for;
use crate::command_line::command::text::{counted, outcome_text, plan_text, server_text};
use crate::command_line::error::{CommandLineError, write_result};
use crate::{Plan, Source};

pub(crate) fn down(
    command_line: &CommandLine,
    arguments: &DownArguments,
    source: &Source,
    out: &mut dyn Write,
) -> Result<(), CommandLineError> {
    let (server, runner) = command_line.runner(&arguments.server, source.clone())?;
    let runner = runner.with_label(arguments.label.clone().unwrap_or_default());
    let command = arguments.command();
    let mut show = |plan: &Plan| {
        let shown = plan_text(plan, "revert", arguments.dry_run);
        write_result(out, format_args!("{}{shown}", server_text(&server)))
    };
    if arguments.dry_run {
        return show(&wait_for(runner.dry_run_down(command))??);
    }
    let prepared = wait_for(runner.prepare_down(command))??;
    let plan = prepared.plan();
    show(plan)?;
    if plan.migrations().is_empty() {
        return Ok(());
    }
    let action = format!("revert {}", counted(plan.migrations().len()));
    let has_agreed = arguments.yes || wait_for(runner.status())??.ledger().is_disposable();
    command_line.confirm(&server, &action, "--yes", has_agreed)?;
    // A fresh down could revert different migrations if another run finished while we waited.
    let reverted = wait_for(prepared.execute())??;
    write_result(
        out,
        format_args!("{}", outcome_text(&reverted, "revert", "reverted")),
    )
}
