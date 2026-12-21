//! The sweep: one answer from the server that says how it reads each code point that is a control
//! character or is not ASCII. The splitter must read every one of them the same way.

use std::collections::{BTreeMap, BTreeSet};

use housemartin_core::{SourceError, TextProblem};

use super::tokens::error_in_probe;

/// The characters that the server reads as white space, and what is wrong with the sweep's answer
/// or with how the splitter reads the code points in it.
pub(super) struct Sweep {
    pub(super) white_space: BTreeSet<char>,
    pub(super) problems: Vec<String>,
}

/// Reads the sweep's answer and checks the splitter against it. `split` gives the splitter's
/// result for a text.
pub(super) fn check(body: &str, split: impl Fn(&str) -> Result<Vec<String>, SourceError>) -> Sweep {
    let (listed, mut problems) = parse(body);
    let mut white_space: BTreeSet<char> = ['\t', '\n', '\u{b}', '\u{c}', '\r', ' ']
        .into_iter()
        .collect();
    for (&character, &kind) in &listed {
        if kind == "Whitespace" {
            white_space.insert(character);
        }
        problems.extend(listed_problem(character, kind, &split));
    }
    if white_space.len() <= 6 {
        problems.push("the sweep lists no white space".to_string());
    }
    problems.extend(unlisted_problems(&listed, &split));
    Sweep {
        white_space,
        problems,
    }
}

/// The code points that the sweep lists, each with the server's token type, and every pair that
/// is not written `CODE:Type`.
fn parse(body: &str) -> (BTreeMap<char, &str>, Vec<String>) {
    let mut problems = Vec::new();
    let mut listed = BTreeMap::new();
    for pair in body.trim_end().split(',') {
        let character = pair
            .split_once(':')
            .and_then(|(hex, kind)| Some((u32::from_str_radix(hex, 16).ok()?, kind)))
            .and_then(|(code, kind)| Some((char::from_u32(code)?, kind)));
        match character {
            Some((character, kind)) => {
                listed.insert(character, kind);
            }
            None => problems.push(format!("the sweep holds {pair:?}, which is not CODE:Type")),
        }
    }
    (listed, problems)
}

/// Whether the splitter reads a code point that the sweep lists the way the server does.
fn listed_problem(
    character: char,
    kind: &str,
    split: impl Fn(&str) -> Result<Vec<String>, SourceError>,
) -> Option<String> {
    let (text, expected) = match kind {
        "Whitespace" if character == '\r' => return None,
        "Whitespace" => {
            let text = format!("{character}SELECT{character}1{character};{character}");
            (text, Ok(vec![format!("SELECT{character}1")]))
        }
        "ErrorSingleQuoteIsNotClosed" => (
            format!("SELECT 1;{character}abcd"),
            Err(error_in_probe(1, TextProblem::UnclosedString)),
        ),
        "ErrorDoubleQuoteIsNotClosed" => (
            format!("SELECT 1;{character}abcd"),
            Err(error_in_probe(1, TextProblem::UnclosedQuotedName)),
        ),
        "Minus" => (
            format!("SELECT 2{character}1"),
            Ok(vec![format!("SELECT 2{character}1")]),
        ),
        other => {
            return Some(format!(
                "the sweep shows U+{:04X} as {other}, which the splitter does not know",
                u32::from(character)
            ));
        }
    };
    let actual = split(&text);
    (actual != expected).then(|| {
        format!(
            "U+{:04X} is {kind} for the server, but the text {text:?} gives {actual:?}, not {expected:?}",
            u32::from(character)
        )
    })
}

/// Every control character and every code point up to U+FFFF that the sweep does not list is an
/// error for the server, so the splitter must refuse it.
fn unlisted_problems(
    listed: &BTreeMap<char, &str>,
    split: impl Fn(&str) -> Result<Vec<String>, SourceError>,
) -> Vec<String> {
    let mut problems = Vec::new();
    let others = (0..0x20_u32)
        .chain([0x7f])
        .chain(0x80..=0xffff)
        .filter_map(char::from_u32)
        .filter(|character| !listed.contains_key(character));
    for character in others {
        let text = format!("SELECT 1;{character}");
        let expected = Err(error_in_probe(
            1,
            TextProblem::UnexpectedCharacter { character },
        ));
        let actual = split(&text);
        if actual != expected {
            problems.push(format!(
                "U+{:04X} is an error for the server, but the text {text:?} gives {actual:?}",
                u32::from(character)
            ));
        }
    }
    problems
}
