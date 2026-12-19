//! The core gives exactly the result that the format's own cases expect.
//!
//! This is a fitness function. The cases in `conformance/` are the format written as data, and
//! every port in another language runs the same ones. If the core drifts from them, a source
//! means one thing to the Rust code and another to a port, and a migration is read or refused
//! differently on two machines without any crash to show it.

mod case;
mod read;

use std::collections::BTreeSet;
use std::fmt;
use std::path::Path;

use housemartin_core::Source;

use case::{Failure, entries, read_case};
use read::{Expected, accepted_problems, refused_problems};

/// Every error kind of the format. Each one needs at least one case.
const KINDS: [&str; 13] = [
    "settings-not-toml",
    "unknown-setting",
    "setting-wrong-type",
    "unsupported-format",
    "unknown-numbering",
    "bad-ledger-database",
    "path-separator",
    "bad-settings-file-name",
    "bad-file-name",
    "version-zero",
    "version-too-large",
    "duplicate-version",
    "version-gap",
];

#[derive(Default)]
struct Run {
    failures: Vec<String>,
    kinds_expected: BTreeSet<&'static str>,
}

impl Run {
    fn fail(&mut self, failure: &impl fmt::Display) {
        self.failures.push(failure.to_string());
    }

    fn check_suite(&mut self, root: &Path) {
        match entries(root) {
            Ok(entries) => {
                for entry in entries {
                    if !matches!(entry.name.as_str(), "README.md" | "read") {
                        self.fail(&Failure::new(
                            &entry.path,
                            "only README.md and the folder read belong in conformance",
                        ));
                    }
                }
            }
            Err(failure) => self.fail(&failure),
        }
        self.check_read_section(&root.join("read"));
    }

    fn check_read_section(&mut self, section: &Path) {
        let cases = match entries(section) {
            Ok(cases) => cases,
            Err(failure) => return self.fail(&failure),
        };
        if cases.is_empty() {
            return self.fail(&Failure::new(section, "the section holds no case"));
        }
        for case in cases {
            if case.is_folder {
                self.check_case(&case.name, &case.path);
            } else {
                self.fail(&Failure::new(&case.path, "a case must be a folder"));
            }
        }
    }

    fn check_case(&mut self, name: &str, folder: &Path) {
        let (files, expected) = match read_case(folder) {
            Ok(case) => case,
            Err(failure) => return self.fail(&failure),
        };
        if let Expected::Refused(refused) = &expected {
            self.kinds_expected.insert(refused.kind());
        }
        let problems = match (Source::read(files.clone()), expected) {
            (Ok(source), Expected::Accepted(expected)) => {
                accepted_problems(&source, &expected, &files)
            }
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
        };
        self.failures.extend(
            problems
                .into_iter()
                .map(|problem| format!("case {name}: {problem}")),
        );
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
            .filter(|kind| !KINDS.contains(kind))
            .collect();
        if !unknown.is_empty() {
            self.failures.push(format!(
                "these error kinds are not in the list of this test: {unknown:?}"
            ));
        }
    }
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
