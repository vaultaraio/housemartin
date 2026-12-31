//! `status` shows what a target holds, as text for people or as JSON for programs. Both are made
//! from one report, so they cannot disagree.

use std::io::Write;

use housemartin_core::{ListedMigration, PlanError};
use serde::Serialize;

use super::server::{Server, wait_for};
use super::text::{counted, lock_text, server_text};
use crate::command_line::CommandLine;
use crate::command_line::arguments::StatusArguments;
use crate::command_line::error::{CommandLineError, write_json, write_result};
use crate::command_line::hint::Typed;
use crate::{LockHolder, Source, Status};

/// What a `status` works from: its options, the source, and what the hints in its text repeat of
/// what was typed.
pub(super) struct Asked<'a> {
    pub(super) arguments: &'a StatusArguments,
    pub(super) source: &'a Source,
    pub(super) typed: &'a Typed,
}

pub(super) fn status(
    command_line: &CommandLine,
    asked: Asked<'_>,
    out: &mut dyn Write,
) -> Result<(), CommandLineError> {
    let Asked {
        arguments,
        source,
        typed,
    } = asked;
    let (server, runner) = command_line.runner(&arguments.server, source.clone())?;
    let status = wait_for(runner.status())??;
    let report = Report::of(&server, &status);
    if arguments.json {
        write_json(out, &report)
    } else {
        write_result(out, format_args!("{}", report.text(typed)))
    }
}

/// Everything that a status says. Its JSON is part of the format.
#[derive(Debug, Serialize)]
struct Report<'a> {
    server: &'a Server,
    ledger_database: &'a str,
    revision: Option<String>,
    lock: Option<&'a LockHolder>,
    lock_guarded: bool,
    migrations: Vec<Entry<'a>>,
    up: Up<'a>,
}

#[derive(Debug, Serialize)]
struct Entry<'a> {
    version: u64,
    name: &'a str,
    file: Option<&'a str>,
    state: &'static str,
    reasons: Vec<Reason<'a>>,
    ahead: bool,
}

#[derive(Debug, Serialize)]
struct Reason<'a> {
    kind: &'static str,
    #[serde(flatten)]
    details: Details<'a>,
    message: String,
}

/// What a reason holds about its kind, with the names that the format gives the details.
#[derive(Debug, Serialize)]
#[serde(untagged)]
enum Details<'a> {
    Statement {
        version: u64,
        section: &'static str,
        position: u32,
    },
    Version {
        version: u64,
    },
    Count {
        count: u64,
        applied: u64,
    },
    File {
        version: u64,
        file: &'a str,
    },
    Name {
        version: u64,
        name: &'a str,
    },
    Below {
        version: u64,
        file: &'a str,
        highest_applied: u64,
    },
    Position {
        version: u64,
        position: u32,
    },
}

/// What an `up` of every pending migration would do now.
#[derive(Debug, Serialize)]
#[serde(tag = "outcome", rename_all = "kebab-case")]
enum Up<'a> {
    Apply { count: usize },
    NothingToDo,
    Refused { reason: Reason<'a> },
}

impl<'a> Report<'a> {
    fn of(server: &'a Server, status: &'a Status) -> Self {
        let up = match status.up_plan().map(|plan| plan.migrations().len()) {
            Ok(0) => Up::NothingToDo,
            Ok(count) => Up::Apply { count },
            Err(error) => Up::Refused {
                reason: Reason::of(error),
            },
        };
        Self {
            server,
            ledger_database: status.ledger_database(),
            revision: status.revision().map(|revision| revision.to_string()),
            lock: status.lock_holder(),
            lock_guarded: status.is_guarded(),
            migrations: status
                .listing()
                .migrations()
                .iter()
                .map(Entry::of)
                .collect(),
            up,
        }
    }

    /// The text for people. It may change, and is not part of the format.
    fn text(&self, typed: &Typed) -> String {
        let revision = self.revision.as_deref().unwrap_or("unavailable");
        let mut lines = vec![
            format!("ledger database: {}", self.ledger_database),
            format!("ledger revision: {revision}"),
        ];
        lines.push(match self.lock {
            None => "lock: none".to_owned(),
            Some(holder) => format!(
                "{}; `up`, `down` and `resolve` are refused while it is held",
                lock_text(holder)
            ),
        });
        if self.lock_guarded {
            lines.push("lock guard: held. Wait for the release or takeover. If interrupted, follow the lock recovery steps in the README.".to_owned());
        } else if let Some(holder) = self.lock {
            if let Some(hint) = typed.hint_for_lock(holder) {
                lines.extend(hint.lines().iter().map(|line| format!("  {line}")));
            } else {
                lines.push(
                    "  Unidentified lock. Follow the lock recovery steps in the README.".to_owned(),
                );
            }
        }
        lines.push("migrations:".to_owned());
        let version_width = self.widest(|entry| entry.version.to_string());
        let name_width = self.widest(|entry| entry.name.to_owned());
        for entry in &self.migrations {
            let Entry {
                version,
                name,
                file,
                state,
                reasons,
                ahead,
            } = entry;
            let no_file = if file.is_none() { "  no file" } else { "" };
            let ahead = if *ahead { "  ahead" } else { "" };
            lines.push(format!(
                "  {version:>version_width$}  {name:<name_width$}  {state}{no_file}{ahead}"
            ));
            for reason in reasons {
                // A reason and its hint start under the name.
                let indent = format!("  {:version_width$}  ", "");
                let reason_lines = reason.lines(typed, self);
                lines.extend(reason_lines.iter().map(|line| format!("{indent}{line}")));
            }
        }
        lines.push(self.up.text());
        lines.push(String::new());
        format!("{}{}", server_text(self.server), lines.join("\n"))
    }

    /// The number of characters of the longest text that `column` gives for a migration.
    fn widest(&self, column: impl Fn(&Entry<'_>) -> String) -> usize {
        self.migrations
            .iter()
            .map(|entry| column(entry).chars().count())
            .max()
            .unwrap_or(0)
    }
}

impl Up<'_> {
    fn text(&self) -> String {
        match self {
            Self::Apply { count } => format!("an up would apply {}", counted(*count)),
            Self::NothingToDo => "an up has nothing to do".to_owned(),
            Self::Refused { reason } => format!(
                "an up would be refused ({}): {}",
                reason.kind, reason.message
            ),
        }
    }
}

impl<'a> Entry<'a> {
    fn of(migration: &'a ListedMigration) -> Self {
        Self {
            version: migration.version().get(),
            name: migration.name(),
            file: migration.file_name(),
            state: migration.state().name(),
            reasons: migration.reasons().iter().map(Reason::of).collect(),
            ahead: migration.is_ahead(),
        }
    }
}

impl<'a> Reason<'a> {
    fn of(error: &'a PlanError) -> Self {
        let details = match error {
            PlanError::StatementWaitingForAPerson {
                version,
                section,
                position,
            } => Details::Statement {
                version: *version,
                section: section.name(),
                position: *position,
            },
            PlanError::MigrationPartlyReverted { version }
            | PlanError::MigrationPartlyApplied { version }
            | PlanError::VersionNotInSource { version }
            | PlanError::VersionNotApplied { version }
            | PlanError::IrreversibleMigration { version } => {
                Details::Version { version: *version }
            }
            PlanError::DownCountTooLarge { count, applied } => Details::Count {
                count: *count,
                applied: *applied,
            },
            PlanError::AppliedMigrationChanged { version, file } => Details::File {
                version: *version,
                file,
            },
            PlanError::AppliedMigrationMissing { version, name } => Details::Name {
                version: *version,
                name,
            },
            PlanError::PendingBelowApplied {
                version,
                file,
                highest_applied,
            } => Details::Below {
                version: *version,
                file,
                highest_applied: *highest_applied,
            },
            PlanError::DoneStatementChanged { version, position } => Details::Position {
                version: *version,
                position: *position,
            },
        };
        Self {
            kind: error.kind(),
            details,
            message: error.to_string(),
        }
    }

    /// The lines of the message, and then of the hint when a person must resolve a statement.
    fn lines(&self, typed: &Typed, report: &Report<'_>) -> Vec<String> {
        let mut lines = vec![self.message.clone()];
        if let Details::Statement {
            version,
            section,
            position,
        } = self.details
        {
            if report.lock.is_some() || report.lock_guarded {
                lines.push("Wait for the lock and guard to clear, then check status again before resolving.".into());
            } else if let Some(revision) = report.revision.as_deref() {
                lines.extend(
                    typed
                        .hint_for_statement((version, section, position), revision)
                        .lines(),
                );
            } else {
                lines
                    .push("Verify the ledger UUID and check status again before resolving.".into());
            }
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use housemartin_core::{PlanError, Section};

    use super::Reason;

    // A status can show only some of these errors, so no test of the command line reaches them all.
    #[test]
    fn every_error_of_a_plan_gives_the_details_that_the_format_names() {
        let file = || String::from("0002_second.sql");
        let cases = [
            (
                PlanError::StatementWaitingForAPerson {
                    version: 2,
                    section: Section::Down,
                    position: 3,
                },
                r#""version":2,"section":"down","position":3"#,
            ),
            (
                PlanError::MigrationPartlyReverted { version: 2 },
                r#""version":2"#,
            ),
            (
                PlanError::MigrationPartlyApplied { version: 3 },
                r#""version":3"#,
            ),
            (
                PlanError::VersionNotInSource { version: 4 },
                r#""version":4"#,
            ),
            (
                PlanError::VersionNotApplied { version: 5 },
                r#""version":5"#,
            ),
            (
                PlanError::IrreversibleMigration { version: 6 },
                r#""version":6"#,
            ),
            (
                PlanError::DownCountTooLarge {
                    count: 7,
                    applied: 2,
                },
                r#""count":7,"applied":2"#,
            ),
            (
                PlanError::AppliedMigrationChanged {
                    version: 2,
                    file: file(),
                },
                r#""version":2,"file":"0002_second.sql""#,
            ),
            (
                PlanError::AppliedMigrationMissing {
                    version: 2,
                    name: "second".into(),
                },
                r#""version":2,"name":"second""#,
            ),
            (
                PlanError::PendingBelowApplied {
                    version: 2,
                    file: file(),
                    highest_applied: 9,
                },
                r#""version":2,"file":"0002_second.sql","highest_applied":9"#,
            ),
            (
                PlanError::DoneStatementChanged {
                    version: 2,
                    position: 3,
                },
                r#""version":2,"position":3"#,
            ),
        ];

        for (error, details) in cases {
            let kind = error.kind();
            let object =
                serde_json::to_string(&Reason::of(&error)).expect("a reason is written as JSON");

            assert_eq!(
                object,
                format!(r#"{{"kind":"{kind}",{details},"message":"{error}"}}"#)
            );
        }
    }
}
