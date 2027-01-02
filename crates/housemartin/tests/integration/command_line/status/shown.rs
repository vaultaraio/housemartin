//! Reads what `status --json` prints as a program would, and compares it and the text with what a
//! test expects.

use std::ffi::OsString;
use std::process::ExitCode;

use housemartin::__private::CommandLine;
use housemartin::PlanError;
use serde::Deserialize;

use crate::command_line::{run_apart, server_url};

/// What `status --json` prints, as a program would read it. A key that is absent is refused, also
/// where its value may be `null`.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Shown {
    pub(super) server: ShownServer,
    pub(super) ledger_database: String,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    pub(super) revision: Option<String>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    pub(super) lock: Option<ShownLock>,
    pub(super) disposable: bool,
    pub(super) migrations: Vec<ShownMigration>,
    pub(super) up: ShownUp,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ShownServer {
    pub(super) url: String,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    pub(super) database: Option<String>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    pub(super) cluster: Option<String>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ShownLock {
    pub(super) user: String,
    pub(super) since: String,
    pub(super) build: String,
    pub(super) label: String,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ShownMigration {
    pub(super) version: u64,
    pub(super) name: String,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    pub(super) file: Option<String>,
    pub(super) state: String,
    pub(super) reasons: Vec<ShownReason>,
    pub(super) ahead: bool,
}

/// A reason holds its kind, its message and the details of its kind.
#[derive(Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ShownReason {
    pub(super) kind: String,
    pub(super) message: String,
    pub(super) version: Option<u64>,
    pub(super) section: Option<String>,
    pub(super) position: Option<u32>,
    pub(super) file: Option<String>,
    pub(super) name: Option<String>,
    pub(super) highest_applied: Option<u64>,
}

impl ShownReason {
    /// The kind and the message of the error, with no details.
    pub(super) fn of(error: &PlanError) -> Self {
        Self {
            kind: error.kind().to_owned(),
            message: error.to_string(),
            ..Self::default()
        }
    }
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(tag = "outcome", rename_all = "kebab-case", deny_unknown_fields)]
pub(super) enum ShownUp {
    Apply { count: u64 },
    NothingToDo,
    Refused { reason: ShownReason },
}

/// A migration of the listing.
pub(super) fn migration(
    version: u64,
    name: &str,
    file: Option<&str>,
    state: &str,
) -> ShownMigration {
    ShownMigration {
        version,
        name: name.to_owned(),
        file: file.map(str::to_owned),
        state: state.to_owned(),
        reasons: Vec::new(),
        ahead: false,
    }
}

/// Runs a status as text and then as JSON, and compares all of both.
pub(super) async fn assert_shows(
    command_line: impl Fn() -> CommandLine,
    arguments: &[OsString],
    text: &str,
    expected: &Shown,
) {
    let ran = run_apart(command_line(), arguments).await;

    assert_eq!(ran.status, ExitCode::SUCCESS, "{}", ran.err);
    assert_eq!(ran.err, "");
    assert_eq!(ran.out, text);

    let mut with_json = arguments.to_vec();
    with_json.push(OsString::from("--json"));
    let ran = run_apart(command_line(), &with_json).await;

    assert_eq!(ran.status, ExitCode::SUCCESS, "{}", ran.err);
    assert_eq!(ran.err, "");
    let object = ran
        .out
        .strip_suffix('\n')
        .unwrap_or_else(|| panic!("no line end after the object: {}", ran.out));
    assert!(!object.contains('\n'), "{}", ran.out);
    let shown: Shown = serde_json::from_str(object)
        .unwrap_or_else(|error| panic!("the output is not the object: {error}: {object}"));
    assert_eq!(&shown, expected);
}

/// What `status --json` shows of the server of the tests, with no database named.
pub(super) fn server() -> ShownServer {
    ShownServer {
        url: server_url(),
        database: None,
        cluster: None,
    }
}
