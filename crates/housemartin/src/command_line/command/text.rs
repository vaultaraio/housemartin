//! The text that more than one command prints, written once so that two commands cannot differ in
//! it: which server, who holds the lock, a plan before and after its run, a count of migrations.

use super::server::Server;
use crate::{LockHolder, Plan, PlannedMigration, Section};

/// The lines that say which server a command works on, and which database and which cluster when
/// one is named. Each line has its line end.
pub(super) fn server_text(server: &Server) -> String {
    let database = server
        .database
        .as_ref()
        .map_or_else(String::new, |database| format!("database: {database}\n"));
    let cluster = server
        .cluster
        .as_ref()
        .map_or_else(String::new, |cluster| format!("cluster: {cluster}\n"));
    format!("server: {}\n{database}{cluster}", server.url)
}

/// The words that say who holds the lock, with no line end, because each command goes on with
/// words of its own.
pub(super) fn lock_text(holder: &LockHolder) -> String {
    let LockHolder {
        user,
        since,
        build,
        label,
    } = holder;
    format!("lock: held by user `{user}` since {since} UTC, build `{build}`, label `{label}`")
}

/// The text of a plan that nothing has carried out yet. It ends with the words that nothing was
/// changed only when nothing will follow it: in a dry run and when the plan is empty.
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
