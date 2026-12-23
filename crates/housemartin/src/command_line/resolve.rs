//! `resolve` records a person's word on a statement: that it ran, or that it did not run. It only
//! records, and sends no statement of a migration.

use std::io::Write;

use housemartin_core::{Section, StatementToResolve};

use super::CommandLine;
use super::arguments::{ResolveArguments, TypedSection};
use super::error::{CommandLineError, write_result};
use super::server::wait_for;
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
    wait_for(runner.resolve(statement, resolution))??;

    // SMELL: `status` writes the same two lines for the server and the database, so a change of
    // their words must be made twice. One text that both commands print would do.
    let database = server
        .database
        .map(|database| format!("database: {database}\n"))
        .unwrap_or_default();
    // The name of a section is also the name of the one command that sends its statements.
    let section = section.name();
    write_result(
        out,
        format_args!(
            "server: {url}\n\
             {database}\
             recorded statement {position} of the {section} of migration {version} as {recorded}\n\
             the next {section} {next}\n",
            url = server.url,
            position = statement.position,
            version = statement.version,
        ),
    )
}
