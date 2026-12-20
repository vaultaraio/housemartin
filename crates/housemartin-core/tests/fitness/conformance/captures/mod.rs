//! The splitter reads SQL the way a real ClickHouse server does.
//!
//! This is a fitness function. A splitter that cuts a migration somewhere other than where the
//! server would reads one statement as two, or two as one, and the runner sends the wrong SQL
//! with no error to show it. The folder `conformance/captures/` holds probes, which are SQL texts,
//! and the answers that a real server gave to them, with the server's version and the date.
//! This test needs no server. It checks that every probe has its answer, and that the splitter
//! agrees with the server's own tokens, with the rows that the server stored, and with its
//! reading of every control character and every non-ASCII code point up to U+FFFF. It also checks
//! that each answer was captured with the request settings that its probe names, and with the
//! server's own settings otherwise.

mod files;
mod sweep;
mod tokens;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use housemartin_core::{Down, Source, SourceError, TextProblem};

use super::case::{entries, read_json};
use super::error::ExpectedError;
use files::{Answer, Answers, Probe, Probes, Splitter};
use tokens::{PROBE_FILE, has_refused_literal, kind_problems, reading};

/// The two lines that stand before the SQL of a probe, so that the probe is the whole down of a
/// valid migration: an up with one statement, then the marker.
const BEFORE_PROBE: &str = "SELECT 1;\n-- housemartin:down\n";
const LINES_BEFORE_PROBE: usize = 2;

/// What the splitter gives for the SQL of a probe, read as the whole down of a migration: the
/// statements of that down, or the error with its line counted in the SQL alone. A probe that
/// holds no statement is the error `empty-down`, which stands for an empty list here.
fn split(sql: &str) -> Result<Vec<String>, SourceError> {
    let text = format!("{BEFORE_PROBE}{sql}");
    let files = BTreeMap::from([(PROBE_FILE.to_string(), text.into_bytes())]);
    match Source::read(files) {
        Ok(source) => Ok(source
            .migrations()
            .iter()
            .flat_map(|migration| match migration.down() {
                Down::Statements(statements) => statements.as_slice(),
                Down::Irreversible => unreachable!("the lines before a probe hold a down marker"),
            })
            .map(|statement| statement.text().to_string())
            .collect()),
        Err(SourceError::BadText {
            line: LINES_BEFORE_PROBE,
            problem: TextProblem::EmptyDown,
            ..
        }) => Ok(Vec::new()),
        Err(error) => Err(with_line_in_probe(error)),
    }
}

/// The error with its line counted from the start of the probe's SQL, not from the lines before it.
fn with_line_in_probe(mut error: SourceError) -> SourceError {
    if let SourceError::BadText { line, .. } = &mut error {
        assert!(
            *line > LINES_BEFORE_PROBE,
            "the lines before a probe gave an error: {error:?}"
        );
        *line -= LINES_BEFORE_PROBE;
    }
    error
}

/// A refusal that the server's tokens cannot confirm, because the server reads valid tokens
/// there. Its evidence is a claim about the answer.
fn is_deliberate_refusal(error: &SourceError) -> bool {
    matches!(
        error,
        SourceError::BadText {
            problem: TextProblem::UnclosedHeredoc
                | TextProblem::AmbiguousNumberEnd
                | TextProblem::EscapeInValues
                | TextProblem::StatementAfterValues
                | TextProblem::SemicolonInValues
                | TextProblem::QuoteInValues
                | TextProblem::StringFollowedByWord
                | TextProblem::InsertFormatData,
            ..
        }
    )
}

fn is_valid_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && !name.ends_with('-')
        && !name.contains("--")
        && name.chars().all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
        })
}

fn probe_problems(probe: &Probe, answer: &Answer, white_space: &BTreeSet<char>) -> Vec<String> {
    let mut problems = record_problems(probe, answer);
    let actual = split(&probe.sql);
    match (&probe.splitter, &actual) {
        (Splitter::Statements(expected), Ok(statements)) if expected == statements => {}
        (Splitter::Error(expected), Err(error)) if *expected == ExpectedError::from(error) => {}
        (expected, actual) => {
            problems.push(format!(
                "the splitter gives {actual:?}, but the probe expects {expected:?}"
            ));
        }
    }
    problems.extend(claim_problems(probe, answer));
    problems.extend(token_problems(probe, answer, &actual, white_space));
    problems
}

/// Whether the answer was captured from the probe as it stands, with the request settings that the
/// probe names, and whether the probe's SQL is the text that the splitter reads.
fn record_problems(probe: &Probe, answer: &Answer) -> Vec<String> {
    let mut problems = Vec::new();
    if probe.sql != answer.sql || probe.table != answer.table {
        problems.push(
            "the answer is for another SQL or another table setting; capture again".to_string(),
        );
    }
    if probe.sql.contains('\r') || probe.sql.starts_with('\u{feff}') {
        problems.push("the SQL holds a CR or starts with a byte-order mark, so the splitter would read other text than the server".to_string());
    }
    if probe.request_settings != answer.request_settings {
        problems.push(format!(
            "the answer was captured with the request settings {:?}, but the probe needs {:?}; capture again",
            answer.request_settings, probe.request_settings
        ));
    }
    if probe.table != probe.rows.is_some() || probe.table != answer.rows.is_some() {
        problems.push("rows must be given exactly when the probe has a table".to_string());
    }
    problems
}

/// Whether each claim that the probe makes about the server's answer holds.
fn claim_problems(probe: &Probe, answer: &Answer) -> Vec<String> {
    let mut problems = Vec::new();
    for text in &probe.answer_contains {
        if !answer.body.contains(text.as_str()) {
            problems.push(format!(
                "the answer {:?} does not hold {text:?}",
                answer.body
            ));
        }
    }
    if !(200..600).contains(&answer.status) {
        problems.push(format!("the answer has the HTTP status {}", answer.status));
    }
    if probe
        .answer_status
        .is_some_and(|status| status != answer.status)
    {
        problems.push(format!(
            "the probe expects the HTTP status {:?}, but the server answered with {}",
            probe.answer_status, answer.status
        ));
    }
    if probe.answer_code.is_some() && probe.answer_code != answer.code {
        problems.push(format!(
            "the probe expects the error code {:?}, but the server answered with {:?}",
            probe.answer_code, answer.code
        ));
    }
    if probe.rows != answer.rows {
        problems.push(format!(
            "the probe expects the rows {:?}, but the server stored {:?}",
            probe.rows, answer.rows
        ));
    }
    problems
}

/// Whether the server's own tokens of the probe agree with what the probe expects of the
/// splitter. A refusal that the tokens cannot confirm needs a claim about the answer instead.
fn token_problems(
    probe: &Probe,
    answer: &Answer,
    actual: &Result<Vec<String>, SourceError>,
    white_space: &BTreeSet<char>,
) -> Vec<String> {
    let mut problems = kind_problems(&probe.sql, &answer.tokens);
    if actual.as_ref().is_err_and(is_deliberate_refusal)
        || has_refused_literal(&probe.sql, &answer.tokens)
    {
        if probe.answer_contains.is_empty()
            && probe.answer_status.is_none()
            && probe.answer_code.is_none()
            && probe.rows.is_none()
        {
            problems.push(
                "a refusal that the server's tokens cannot confirm needs a claim about the answer"
                    .to_string(),
            );
        }
    } else {
        let from_tokens = reading(&probe.sql, &answer.tokens, white_space);
        match (&probe.splitter, from_tokens) {
            (Splitter::Statements(expected), Ok(statements)) if *expected == statements => {}
            (Splitter::Error(expected), Err(error)) if *expected == ExpectedError::from(&error) => {
            }
            (expected, from_tokens) => problems.push(format!(
                "the server's tokens give {from_tokens:?}, but the probe expects {expected:?}"
            )),
        }
    }
    problems
}

/// The files in `captures/` other than the two that belong there.
fn stray_problems(folder: &Path) -> Result<Vec<String>, String> {
    let entries = entries(folder).map_err(|failure| failure.to_string())?;
    Ok(entries
        .into_iter()
        .filter(|entry| {
            entry.is_folder || !matches!(entry.name.as_str(), "probes.json" | "answers.json")
        })
        .map(|entry| {
            format!(
                "{:?}: only probes.json and answers.json belong here",
                entry.path
            )
        })
        .collect())
}

/// Names used twice, probe names that are not well formed, and answers that no probe has.
fn name_problems(probes: &Probes, answers: &Answers) -> Vec<String> {
    let mut problems = Vec::new();
    let mut answer_names = BTreeSet::new();
    for answer in &answers.answers {
        if !answer_names.insert(answer.name.as_str()) {
            problems.push(format!("two answers are named {}", answer.name));
        }
    }
    let mut probe_names = BTreeSet::new();
    for probe in &probes.probes {
        if !probe_names.insert(probe.name.as_str()) {
            problems.push(format!("two probes are named {}", probe.name));
        }
        if !is_valid_name(&probe.name) {
            problems.push(format!(
                "probe {}: use lowercase words joined with hyphens",
                probe.name
            ));
        }
    }
    for name in answer_names.difference(&probe_names) {
        problems.push(format!("the answer {name} has no probe"));
    }
    problems
}

fn check(folder: &Path) -> Vec<String> {
    let mut problems = match stray_problems(folder) {
        Ok(problems) => problems,
        Err(failure) => return vec![failure],
    };
    let (probes, answers) = match (
        read_json::<Probes>(&folder.join("probes.json")),
        read_json::<Answers>(&folder.join("answers.json")),
    ) {
        (Ok(probes), Ok(answers)) => (probes, answers),
        (probes, answers) => {
            return [probes.err(), answers.err()]
                .into_iter()
                .flatten()
                .map(|failure| failure.to_string())
                .collect();
        }
    };

    if answers.server.is_empty() || answers.captured.is_empty() {
        problems.push(
            "answers.json must name the server's version and the date of the capture".to_string(),
        );
    }
    problems.extend(name_problems(&probes, &answers));

    if probes.sweep.sql != answers.sweep.sql {
        problems.push("the answer of the sweep is for another SQL; capture again".to_string());
    }
    if answers.sweep.status != 200 || answers.sweep.code.is_some() {
        problems.push("the sweep failed on the server".to_string());
    }
    let sweep = sweep::check(&answers.sweep.body, split);
    problems.extend(sweep.problems);

    let answer_by_name: BTreeMap<_, _> = answers
        .answers
        .iter()
        .map(|answer| (answer.name.as_str(), answer))
        .collect();
    for probe in &probes.probes {
        match answer_by_name.get(probe.name.as_str()) {
            Some(answer) => problems.extend(
                probe_problems(probe, answer, &sweep.white_space)
                    .into_iter()
                    .map(|problem| format!("probe {}: {problem}", probe.name)),
            ),
            None => problems.push(format!("probe {} has no answer; capture again", probe.name)),
        }
    }
    problems
}

#[test]
fn the_splitter_agrees_with_every_capture() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance/captures");
    let problems = check(&folder);
    assert!(
        problems.is_empty(),
        "the splitter disagrees with the captures:\n{}",
        problems.join("\n")
    );
}
