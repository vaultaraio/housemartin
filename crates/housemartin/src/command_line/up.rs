//! `up` applies the pending migrations and says which ones. The text of a plan and of a finished
//! run is written here for `down` too.

use std::io::Write;

use super::CommandLine;
use super::arguments::UpArguments;
use super::error::{CommandLineError, write_result};
use super::server::{Server, wait_for};
use crate::{Plan, PlannedMigration, Section, Source};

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

// SMELL: `status` writes the same lines in its own code. One function for both would keep them the
// same.
pub(super) fn server_text(server: &Server) -> String {
    let database = server
        .database
        .as_ref()
        .map_or_else(String::new, |database| format!("database: {database}\n"));
    format!("server: {}\n{database}", server.url)
}

/// The text of a plan that nothing has carried out yet. It ends with the words that nothing was
/// changed only when nothing will follow it: in a dry run and when the plan is empty.
// SMELL: `down` takes this function, `server_text`, `outcome_text` and `counted` from the file of
// `up`. The text that both commands print needs a file of its own.
pub(super) fn plan_text(plan: &Plan, section: Section, is_dry_run: bool) -> String {
    let (verb, _) = verbs(section);
    let would = format!("would {verb}");
    let mut lines = Vec::new();
    for migration in plan.migrations() {
        lines.push(migration_line(&would, migration));
        for statement in migration.statements() {
            lines.push(format!("  statement {}:", statement.position()));
            let text = statement.text().lines();
            lines.extend(text.map(|line| format!("    {line}")));
        }
    }
    let summary = match plan.migrations().len() {
        0 => format!("nothing to {verb}"),
        count => format!("{would} {}", counted(count)),
    };
    let nothing_follows = is_dry_run || plan.migrations().is_empty();
    lines.push(if nothing_follows {
        format!("{summary}; nothing was changed")
    } else {
        summary
    });
    lines.push(String::new());
    lines.join("\n")
}

/// The text of a plan that a run has carried out.
pub(super) fn outcome_text(plan: &Plan, section: Section) -> String {
    let (verb, done) = verbs(section);
    let mut lines: Vec<String> = plan
        .migrations()
        .iter()
        .map(|migration| migration_line(done, migration))
        .collect();
    if !plan.ahead().is_empty() {
        let versions: Vec<String> = plan
            .ahead()
            .iter()
            .map(|version| version.get().to_string())
            .collect();
        lines.push(format!(
            "the target is ahead of the source; applied migrations with no file: {}",
            versions.join(", ")
        ));
    }
    lines.push(match plan.migrations().len() {
        0 => format!("nothing to {verb}"),
        count => format!("{done} {}", counted(count)),
    });
    lines.push(String::new());
    lines.join("\n")
}

pub(super) fn counted(count: usize) -> String {
    if count == 1 {
        String::from("1 migration")
    } else {
        format!("{count} migrations")
    }
}

fn verbs(section: Section) -> (&'static str, &'static str) {
    match section {
        Section::Up => ("apply", "applied"),
        Section::Down => ("revert", "reverted"),
    }
}

fn migration_line(words: &str, migration: &PlannedMigration) -> String {
    format!("{words} {} {}", migration.version().get(), migration.name())
}
