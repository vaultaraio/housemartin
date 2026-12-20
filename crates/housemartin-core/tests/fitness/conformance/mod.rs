//! The core gives exactly the result that the format's own cases expect.
//!
//! This is a fitness function. The cases in `conformance/` are the format written as data, and
//! every port in another language runs the same ones. If the core drifts from them, a source
//! means one thing to the Rust code and another to a port, and a migration is read, refused or
//! hashed differently on two machines without any crash to show it.

mod captures;
mod case;
mod checksum;
mod error;
mod expected;
mod read;
mod statements;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

use housemartin_core::{Source, SourceError};

use case::{Failure, entries, read_case};
use checksum::{ExpectedChecksums, checksum_problems};
use error::KINDS;
use expected::{Expected, refused_problems};
use read::{ExpectedSource, accepted_problems};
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
                        "README.md" | "read" | "checksum" | "statements" | "captures"
                    ) {
                        self.fail(&Failure::new(
                            &entry.path,
                            "only README.md and the folders read, checksum, statements and captures belong in conformance",
                        ));
                    }
                }
            }
            Err(failure) => self.fail(&failure),
        }
        self.check_cases_in(root, "read", Self::check_read_case);
        self.check_cases_in(root, "checksum", Self::check_checksum_case);
        self.check_cases_in(root, "statements", Self::check_statements_case);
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
        let (files, expected) = read_case::<Expected<ExpectedSource>>(folder)?;
        let result = Source::read(files.clone());
        Ok(self.compare(result, expected, |source, expected| {
            let mut problems = accepted_problems(source, expected);
            problems.extend(bytes_problems(source, &files));
            problems
        }))
    }

    fn check_statements_case(&mut self, folder: &Path) -> Result<Vec<String>, Failure> {
        let (files, expected) = read_case::<Expected<ExpectedStatements>>(folder)?;
        let result = Source::read(files);
        Ok(self.compare(result, expected, statements_problems))
    }

    /// Compares what the core gave with what a case expects, and notes the error kind that the
    /// case expects, if any. `accepted_problems` compares a source that was accepted.
    fn compare<A>(
        &mut self,
        result: Result<Source, SourceError>,
        expected: Expected<A>,
        accepted_problems: impl FnOnce(&Source, &A) -> Vec<String>,
    ) -> Vec<String> {
        if let Expected::Refused(refused) = &expected {
            self.kinds_expected.insert(refused.kind().to_string());
        }
        match (result, expected) {
            (Ok(source), Expected::Accepted(expected)) => accepted_problems(&source, &expected),
            (Err(error), Expected::Refused(expected)) => refused_problems(&error, &expected),
            (Ok(_), Expected::Refused(expected)) => {
                vec![format!(
                    "expected the error {}, got a source",
                    expected.kind()
                )]
            }
            (Err(error), Expected::Accepted(_)) => {
                vec![format!(
                    "expected a source, got the error {}: {error}",
                    error.kind()
                )]
            }
        }
    }

    fn check_checksum_case(&mut self, folder: &Path) -> Result<Vec<String>, Failure> {
        let (files, expected) = read_case::<ExpectedChecksums>(folder)?;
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
