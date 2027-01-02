//! `mark disposable` takes away the question of `down`, so it asks one itself.

use std::io::Write;

use super::server::wait_for;
use super::text::server_text;
use crate::command_line::CommandLine;
use crate::command_line::arguments::{MarkArguments, TypedMark};
use crate::command_line::error::{CommandLineError, write_result};
use crate::{Mark, Source};

pub(super) fn mark(
    command_line: &CommandLine,
    arguments: &MarkArguments,
    source: &Source,
    out: &mut dyn Write,
) -> Result<(), CommandLineError> {
    let (server, runner) = command_line.runner(&arguments.server, source.clone())?;
    let runner = runner.with_label(arguments.label.clone().unwrap_or_default());
    write_result(out, format_args!("{}", server_text(&server)))?;
    let (mark, name, effect) = match arguments.mark {
        TypedMark::Disposable => {
            let action = "mark the target as disposable (its data may then be destroyed: `down` reverts with no question, and `rebuild` is allowed)";
            command_line.confirm(&server, action, "--yes", arguments.yes)?;
            (Mark::Disposable, "disposable", "reverts with no question")
        }
        TypedMark::Protected => (Mark::Protected, "protected", "asks before it reverts"),
    };
    let is_disposable = mark == Mark::Disposable;
    let rebuild = if is_disposable { "allowed" } else { "refused" };
    let text = if wait_for(runner.mark(mark))?? {
        format!("marked the target as {name}: `down` {effect}, and `rebuild` is {rebuild}\n")
    } else {
        format!("the target is already {name}; no row was written\n")
    };
    write_result(out, format_args!("{text}"))
}
