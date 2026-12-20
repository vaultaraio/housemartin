//! The two files of `conformance/captures/`: the probes that a person wrote, and the answers that
//! the capture command wrote. Both refuse a field they do not know.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::conformance::error::ExpectedError;

/// `probes.json`: SQL texts, and what the splitter must do with each.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Probes {
    pub(super) probes: Vec<Probe>,
    pub(super) sweep: Sweep,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Probe {
    pub(super) name: String,
    /// The whole body of the request. The splitter reads it as the whole down of a migration.
    pub(super) sql: String,
    /// The probe runs in the scratch database, and its answer lists the rows of its tables.
    #[serde(default)]
    pub(super) table: bool,
    /// Settings sent in the URL of the request. Without them the server's own settings apply.
    #[serde(default)]
    pub(super) request_settings: BTreeMap<String, String>,
    pub(super) splitter: Splitter,
    /// Texts that the body of the server's answer must hold.
    #[serde(default)]
    pub(super) answer_contains: Vec<String>,
    /// The HTTP status that the server must answer with, if the probe says what it is.
    pub(super) answer_status: Option<u16>,
    /// The error code that the server must answer with, if the probe says what it is.
    pub(super) answer_code: Option<u32>,
    /// The rows that the scratch tables must hold after the probe, sorted.
    pub(super) rows: Option<Vec<String>>,
}

/// What the splitter must give for the SQL of a probe, read as the whole down of a migration. An
/// error names its line in the SQL alone.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Splitter {
    Statements(Vec<String>),
    Error(ExpectedError),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Sweep {
    pub(super) sql: String,
}

/// `answers.json`: what a real server said, written only by the capture command.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Answers {
    pub(super) server: String,
    pub(super) captured: String,
    pub(super) answers: Vec<Answer>,
    pub(super) sweep: SweepAnswer,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Answer {
    pub(super) name: String,
    pub(super) sql: String,
    pub(super) table: bool,
    /// Every setting that was sent in the URL of the request.
    pub(super) request_settings: BTreeMap<String, String>,
    pub(super) status: u16,
    pub(super) code: Option<u32>,
    pub(super) body: String,
    pub(super) tokens: Vec<ServerToken>,
    pub(super) rows: Option<Vec<String>>,
}

/// A token as the server's own lexer reads it, with byte offsets into the SQL of the probe.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ServerToken {
    pub(super) begin: usize,
    pub(super) end: usize,
    #[serde(rename = "type")]
    pub(super) kind: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SweepAnswer {
    pub(super) sql: String,
    pub(super) status: u16,
    pub(super) code: Option<u32>,
    pub(super) body: String,
}
