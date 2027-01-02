//! The core gives exactly the result that the format's own cases expect.
//!
//! This is a fitness function. The cases in `conformance/` are the format written as data, and
//! every port in another language runs the same ones. If the core drifts from them, a source
//! means one thing to the Rust code and another to a port, and a migration is read, refused or
//! hashed differently on two machines without any crash to show it. The same holds for a ledger:
//! the two would then disagree on what is applied. It holds for a plan above all: a wrong plan
//! sends the wrong SQL to a database. And for a resolve: a wrong result of the rule lets a person
//! record a word for a statement that the format does not let them resolve, or shuts the way out
//! of a failure.

mod captures;
mod case;
mod checksum;
mod error;
mod expected;
mod ledger;
mod listing;
mod parse_check;
mod plan;
mod read;
mod resolve;
mod statements;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

use housemartin_core::{LedgerState, Listing, Plan, Source, UpCommand};

use case::{Case, Failure, entries};
use checksum::{ExpectedChecksums, checksum_problems};
use error::{ExpectedError, KINDS};
use expected::{Expected, refused_problems};
use ledger::{ExpectedLedger, LedgerFile, state_problems};
use listing::{ExpectedListing, listing_problems, plan_problems};
use parse_check::{ExpectedCut, StatementFile, cut_problems};
use plan::{
    CommandFile, ExpectedDownPlan, ExpectedRebuild, ExpectedUpPlan, down_problems,
    rebuild_problems, up_problems,
};
use read::{ExpectedSource, accepted_problems};
use resolve::{ExpectedResolve, ResolveFile, resolve_problems};
use statements::{ExpectedStatements, statements_problems};

#[derive(Default)]
struct Run {
    failures: Vec<String>,
    kinds_expected: BTreeSet<String>,
}

impl Run {
    fn fail(&mut self, failure: &impl fmt::Display) {
        self.failures.push(failure.to_string());
    }

    fn check_suite(&mut self, root: &Path) {
        match entries(root) {
            Ok(entries) => {
                for entry in entries {
                    if !matches!(
                        entry.name.as_str(),
                        "README.md"
                            | "read"
                            | "checksum"
                            | "statements"
                            | "ledger"
                            | "plan"
                            | "listing"
                            | "parse-check"
                            | "resolve"
                            | "captures"
                    ) {
                        self.fail(&Failure::new(
                            &entry.path,
                            "only README.md and the folders read, checksum, statements, ledger, plan, listing, parse-check, resolve and captures belong in conformance",
                        ));
                    }
                }
            }
            Err(failure) => self.fail(&failure),
        }
        self.check_cases_in(root, "read", Self::check_read_case);
        self.check_cases_in(root, "checksum", Self::check_checksum_case);
        self.check_cases_in(root, "statements", Self::check_statements_case);
        self.check_cases_in(root, "ledger", Self::check_ledger_case);
        self.check_cases_in(root, "plan", Self::check_plan_case);
        self.check_cases_in(root, "listing", Self::check_listing_case);
        self.check_cases_in(root, "parse-check", Self::check_parse_check_case);
        self.check_cases_in(root, "resolve", Self::check_resolve_case);
    }

    /// Runs `check_case` on every case in the folder `name` and records what it finds wrong.
    fn check_cases_in(
        &mut self,
        root: &Path,
        name: &str,
        check_case: fn(&mut Self, &Path) -> Result<Vec<String>, Failure>,
    ) {
        let folder = root.join(name);
        let cases = match entries(&folder) {
            Ok(cases) => cases,
            Err(failure) => return self.fail(&failure),
        };
        if cases.is_empty() {
            return self.fail(&Failure::new(&folder, "the folder holds no case"));
        }
        for case in cases {
            if !case.is_folder {
                self.fail(&Failure::new(&case.path, "a case must be a folder"));
                continue;
            }
            match check_case(self, &case.path) {
                Ok(problems) => self.failures.extend(
                    problems
                        .into_iter()
                        .map(|problem| format!("case {name}/{}: {problem}", case.name)),
                ),
                Err(failure) => self.fail(&failure),
            }
        }
    }

    fn check_read_case(&mut self, folder: &Path) -> Result<Vec<String>, Failure> {
        let case = Case::open(folder, &["source/", "expected.json"])?;
        let expected: Expected<ExpectedSource> = case.json("expected.json")?;
        let files = case.source.unwrap_or_default();
        let result = Source::read(files.clone());
        Ok(self.compare(result, &expected, |source, expected| {
            let mut problems = accepted_problems(source, expected);
            problems.extend(bytes_problems(source, &files));
            problems
        }))
    }

    fn check_statements_case(&mut self, folder: &Path) -> Result<Vec<String>, Failure> {
        let case = Case::open(folder, &["source/", "expected.json"])?;
        let expected: Expected<ExpectedStatements> = case.json("expected.json")?;
        let result = Source::read(case.source.unwrap_or_default());
        Ok(self.compare(result, &expected, statements_problems))
    }

    /// Reads the ledger of a case twice, with the rows in the order of the file and in reverse,
    /// because the order in which the rows are given must not change the result.
    fn check_ledger_case(&mut self, folder: &Path) -> Result<Vec<String>, Failure> {
        let case = Case::open(folder, &["ledger.json", "expected.json"])?;
        let mut rows = case.json::<LedgerFile>("ledger.json")?.into_rows();
        let expected: Expected<ExpectedLedger> = case.json("expected.json")?;
        let in_file_order = LedgerState::read(rows.clone());
        rows.reverse();
        let in_reverse_order = LedgerState::read(rows);
        let mut problems = self.compare(in_file_order, &expected, state_problems);
        problems.extend(
            self.compare(in_reverse_order, &expected, state_problems)
                .into_iter()
                .map(|problem| format!("with the rows in reverse order: {problem}")),
        );
        Ok(problems)
    }

    /// Asks the core for the plan of a case. The source and the ledger of such a case are always
    /// ones that the core accepts, and a case of a down holds no source.
    fn check_plan_case(&mut self, folder: &Path) -> Result<Vec<String>, Failure> {
        let case = Case::open(
            folder,
            &["source/", "ledger.json", "command.json", "expected.json"],
        )?;
        let ledger = accepted_ledger(&case, folder)?;
        match case.json("command.json")? {
            CommandFile::Up(arguments) => {
                let expected: Expected<ExpectedUpPlan> = case.json("expected.json")?;
                let source = accepted_source(&case, folder)?;
                let result = Plan::up(&source, &ledger, arguments.command());
                Ok(self.compare(result, &expected, up_problems))
            }
            CommandFile::Down(arguments) => {
                if case.source.is_some() {
                    return Err(Failure::new(folder, "a case of a down holds no source"));
                }
                let expected: Expected<ExpectedDownPlan> = case.json("expected.json")?;
                let result = Plan::down(&ledger, arguments.command());
                Ok(self.compare(result, &expected, down_problems))
            }
            CommandFile::Adopt(arguments) => {
                let expected: Expected<ExpectedUpPlan> = case.json("expected.json")?;
                let source = accepted_source(&case, folder)?;
                let result = Plan::adopt(&source, &ledger, arguments.to);
                Ok(self.compare(result, &expected, up_problems))
            }
            CommandFile::Rebuild(_) => {
                let expected: Expected<ExpectedRebuild> = case.json("expected.json")?;
                let source = accepted_source(&case, folder)?;
                let result = Plan::rebuild(&source, &ledger);
                Ok(self.compare(result, &expected, rebuild_problems))
            }
        }
    }

    fn check_listing_case(&mut self, folder: &Path) -> Result<Vec<String>, Failure> {
        let case = Case::open(folder, &["source/", "ledger.json", "expected.json"])?;
        let ledger = accepted_ledger(&case, folder)?;
        let expected: ExpectedListing = case.json("expected.json")?;
        let source = accepted_source(&case, folder)?;
        Ok(listing_problems(&Listing::of(&source, &ledger), &expected))
    }

    fn check_resolve_case(&mut self, folder: &Path) -> Result<Vec<String>, Failure> {
        let case = Case::open(folder, &["ledger.json", "command.json", "expected.json"])?;
        let ledger = accepted_ledger(&case, folder)?;
        let statement = case.json::<ResolveFile>("command.json")?.statement();
        let expected: Expected<ExpectedResolve> = case.json("expected.json")?;
        let result = statement.migration_in(&ledger);
        Ok(self.compare(result, &expected, resolve_problems))
    }

    fn check_parse_check_case(&mut self, folder: &Path) -> Result<Vec<String>, Failure> {
        let case = Case::open(folder, &["statement.json", "expected.json"])?;
        let statement: StatementFile = case.json("statement.json")?;
        let expected: ExpectedCut = case.json("expected.json")?;
        Ok(cut_problems(&statement, &expected))
    }

    /// Compares what the core gave with what a case expects, and notes the error kind that the
    /// case expects, if any. `accepted_problems` compares what the core accepted.
    fn compare<T, E, A>(
        &mut self,
        result: Result<T, E>,
        expected: &Expected<A>,
        accepted_problems: impl FnOnce(&T, &A) -> Vec<String>,
    ) -> Vec<String>
    where
        E: fmt::Display,
        ExpectedError: for<'error> From<&'error E>,
    {
        if let Expected::Refused(refused) = expected {
            self.kinds_expected.insert(refused.kind().to_string());
        }
        match (result, expected) {
            (Ok(accepted), Expected::Accepted(expected)) => accepted_problems(&accepted, expected),
            (Err(error), Expected::Refused(expected)) => refused_problems(&error, expected),
            (Ok(_), Expected::Refused(expected)) => {
                vec![format!(
                    "expected the error {}, but it was accepted",
                    expected.kind()
                )]
            }
            (Err(error), Expected::Accepted(_)) => {
                vec![format!(
                    "expected it to be accepted, got the error {}: {error}",
                    ExpectedError::from(&error).kind()
                )]
            }
        }
    }

    fn check_checksum_case(&mut self, folder: &Path) -> Result<Vec<String>, Failure> {
        let case = Case::open(folder, &["source/", "expected.json"])?;
        let expected: ExpectedChecksums = case.json("expected.json")?;
        let files = case.source.unwrap_or_default();
        Ok(match Source::read(files.clone()) {
            Ok(source) => {
                let mut problems = checksum_problems(&source, &expected);
                problems.extend(bytes_problems(&source, &files));
                problems
            }
            Err(error) => vec![format!(
                "expected a source, got the error {}: {error}",
                error.kind()
            )],
        })
    }

    fn check_every_kind_has_a_case(&mut self) {
        let missing: Vec<_> = KINDS
            .iter()
            .filter(|kind| !self.kinds_expected.contains(**kind))
            .collect();
        if !missing.is_empty() {
            self.failures
                .push(format!("no case expects these error kinds: {missing:?}"));
        }
        let unknown: Vec<_> = self
            .kinds_expected
            .iter()
            .filter(|kind| !KINDS.contains(&kind.as_str()))
            .collect();
        if !unknown.is_empty() {
            self.failures.push(format!(
                "these error kinds are not in the list of this test: {unknown:?}"
            ));
        }
    }
}

/// The state of the ledger of a case whose ledger is always one that the core accepts.
fn accepted_ledger(case: &Case, folder: &Path) -> Result<LedgerState, Failure> {
    let rows = case.json::<LedgerFile>("ledger.json")?.into_rows();
    LedgerState::read(rows).map_err(|error| {
        Failure::new(
            folder,
            format!("the ledger is refused with {}: {error}", error.kind()),
        )
    })
}

/// The source of a case whose source is always one that the core accepts.
fn accepted_source(case: &Case, folder: &Path) -> Result<Source, Failure> {
    let files = case.source.clone().unwrap_or_default();
    Source::read(files).map_err(|error| {
        Failure::new(
            folder,
            format!("the source is refused with {}: {error}", error.kind()),
        )
    })
}

/// A migration gives back the bytes of its file, whatever its checksum is made of.
fn bytes_problems(source: &Source, files: &BTreeMap<String, Vec<u8>>) -> Vec<String> {
    source
        .migrations()
        .iter()
        .filter(|migration| {
            files.get(migration.file_name()).map(Vec::as_slice) != Some(migration.bytes())
        })
        .map(|migration| {
            format!(
                "the bytes of {} are not the bytes of its file",
                migration.file_name()
            )
        })
        .collect()
}

#[test]
fn every_conformance_case_passes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance");
    let mut run = Run::default();
    run.check_suite(&root);
    run.check_every_kind_has_a_case();
    assert!(
        run.failures.is_empty(),
        "the conformance suite failed:\n{}",
        run.failures.join("\n")
    );
}

/// This is a fitness function. A person reads the listing of a status before an `up`. If the plan
/// of an up and the listing told two stories, a status would show no reason while `up` is refused,
/// or a reason while `up` runs, and nothing would crash to show it. It reads every up of
/// everything in `plan/`, and every case in `listing/`, which is a source and a ledger too.
#[test]
fn an_up_of_everything_is_refused_for_the_first_reason_of_the_listing() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance");
    let mut failures = Vec::new();
    let mut compared = 0;
    for folder in ["plan", "listing"] {
        let cases = match entries(&root.join(folder)) {
            Ok(cases) => cases,
            Err(failure) => panic!("{failure}"),
        };
        for case_folder in cases {
            match up_of_everything(&case_folder.path) {
                Ok(Some((source, ledger))) => {
                    compared += 1;
                    failures.extend(
                        plan_problems(&source, &ledger).into_iter().map(|problem| {
                            format!("case {folder}/{}: {problem}", case_folder.name)
                        }),
                    );
                }
                Ok(None) => {}
                Err(failure) => failures.push(failure.to_string()),
            }
        }
    }
    assert!(compared > 0, "no case was compared");
    assert!(
        failures.is_empty(),
        "the plan and the listing disagree:\n{}",
        failures.join("\n")
    );
}

/// The source and the ledger of a case, when they can be used for an up of everything. A case with
/// another command gives `None`, and a case with no command is one of `listing/`.
fn up_of_everything(path: &Path) -> Result<Option<(Source, LedgerState)>, Failure> {
    let case = Case::open(
        path,
        &["source/", "ledger.json", "command.json", "expected.json"],
    )?;
    if path.join("command.json").is_file() {
        let command: CommandFile = case.json("command.json")?;
        if !matches!(command, CommandFile::Up(arguments) if arguments.command() == UpCommand::All) {
            return Ok(None);
        }
    }
    Ok(Some((
        accepted_source(&case, path)?,
        accepted_ledger(&case, path)?,
    )))
}
