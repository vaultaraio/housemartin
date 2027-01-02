//! `adopt` takes a person's word about the target, so it shows what it would record and asks first.

use std::io::Write;

use crate::Source;
use crate::command_line::CommandLine;
use crate::command_line::arguments::AdoptArguments;
use crate::command_line::command::server::wait_for;
use crate::command_line::command::text::{counted, outcome_text, plan_text, server_text};
use crate::command_line::error::{CommandLineError, write_result};

const ON_TRUST: &str = "an adopt records each migration above as applied and runs none of them; nothing checks that the target already holds their result\n";

pub(crate) fn adopt(
    command_line: &CommandLine,
    arguments: &AdoptArguments,
    source: &Source,
    out: &mut dyn Write,
) -> Result<(), CommandLineError> {
    let (server, runner) = command_line.runner(&arguments.server, source.clone())?;
    let runner = runner.with_label(arguments.label.clone().unwrap_or_default());
    let plan = wait_for(runner.dry_run_adopt(arguments.to))??;
    let ends_here = arguments.dry_run || plan.migrations().is_empty();
    let shown = plan_text(&plan, "adopt", arguments.dry_run);
    let note = if ends_here { "" } else { ON_TRUST };
    write_result(out, format_args!("{}{shown}{note}", server_text(&server)))?;
    if ends_here {
        return Ok(());
    }
    let action = format!("adopt {}", counted(plan.migrations().len()));
    command_line.confirm(&server, &action, "--yes", arguments.yes)?;
    // The run plans again, so it can differ from the list if another run finished while we waited.
    let adopted = wait_for(runner.adopt(arguments.to))??;
    let text = outcome_text(&adopted, "adopt", "adopted");
    write_result(out, format_args!("{text}"))
}
