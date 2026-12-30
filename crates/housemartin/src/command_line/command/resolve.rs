//! `resolve` records a person's word on a statement: that it ran, or that it did not run. It only
//! records, and sends no statement of a migration.

use std::io::Write;

use housemartin_core::{Section, StatementToResolve};

use super::server::wait_for;
use super::text::server_text;
use crate::command_line::CommandLine;
use crate::command_line::arguments::{ResolveArguments, TypedSection};
use crate::command_line::error::{CommandLineError, write_result};
use crate::{Resolution, Source};

pub(super) fn resolve(
    command_line: &CommandLine,
    arguments: &ResolveArguments,
    source: &Source,
    out: &mut dyn Write,
) -> Result<(), CommandLineError> {
    let (server, runner) = command_line.runner(&arguments.server, source.clone())?;
    let section = match arguments.section {
        TypedSection::Up => Section::Up,
        TypedSection::Down => Section::Down,
    };
    let statement = StatementToResolve {
        version: arguments.migration,
        section,
        position: arguments.statement,
    };
    // The parser takes exactly one of the two flags, so `not_run` is the opposite of `ran`.
    let (resolution, recorded, next) = if arguments.resolution.ran {
        (Resolution::Ran, "ran", "leaves the statement out")
    } else {
        (Resolution::NotRun, "not run", "sends the statement again")
    };
    let runner = runner.with_label(arguments.label.clone().unwrap_or_default());
    wait_for(runner.resolve(statement, resolution, arguments.at.clone()))??;

    // The name of a section is also the name of the one command that sends its statements.
    let section = section.name();
    write_result(
        out,
        format_args!(
            "{}recorded statement {position} of the {section} of migration {version} as {recorded}\n\
             the next {section} {next}\n",
            server_text(&server),
            position = statement.position,
            version = statement.version,
        ),
    )
}
