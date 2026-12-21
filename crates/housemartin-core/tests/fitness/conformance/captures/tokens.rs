//! What the server's own tokens of a probe say: that every token is of a kind the splitter knows,
//! and which statements or which error the splitter must give for the probe.

use std::collections::BTreeSet;

use housemartin_core::{SourceError, TextProblem};

use super::files::ServerToken;

/// The file name that a probe's source has, as the probes' expectations name it.
pub(super) const PROBE_FILE: &str = "0001_probe.sql";

/// Token types that hold no semicolon and start nothing the splitter must know. A type that is
/// not here, and is not one of the kinds in `Class`, fails the test, so a type that a later
/// server adds shows up at the next capture.
const ORDINARY: [&str; 31] = [
    "Arrow",
    "Asterisk",
    "At",
    "BareWord",
    "Caret",
    "ClosingCurlyBrace",
    "ClosingRoundBracket",
    "ClosingSquareBracket",
    "Colon",
    "Comma",
    "Concatenation",
    "DollarSign",
    "Dot",
    "DoubleColon",
    "Equals",
    "Greater",
    "Less",
    "LessOrEquals",
    "Minus",
    "NotEquals",
    "Number",
    "OpeningCurlyBrace",
    "OpeningRoundBracket",
    "OpeningSquareBracket",
    "Percent",
    "PipeMark",
    "Plus",
    "QuestionMark",
    "Slash",
    "Tilde",
    "VerticalDelimiter",
];

#[derive(PartialEq)]
enum Class {
    WhiteSpace,
    Comment,
    Semicolon,
    /// A token that can hold a semicolon without ending the statement.
    Opener,
    Ordinary,
    Error,
}

fn class_of(kind: &str) -> Option<Class> {
    match kind {
        "Whitespace" | "EndOfStream" => Some(Class::WhiteSpace),
        "Comment" => Some(Class::Comment),
        "Semicolon" => Some(Class::Semicolon),
        "StringLiteral" | "QuotedIdentifier" | "HereDoc" => Some(Class::Opener),
        kind if kind.starts_with("Error") => Some(Class::Error),
        kind if ORDINARY.contains(&kind) => Some(Class::Ordinary),
        _ => None,
    }
}

fn text_of<'a>(sql: &'a str, token: &ServerToken) -> Option<&'a str> {
    sql.get(token.begin..token.end)
}

/// Problems with the kinds of the tokens: a kind that is not known, a token that holds a
/// semicolon and starts with something other than its opening characters, a size error.
pub(super) fn kind_problems(sql: &str, tokens: &[ServerToken]) -> Vec<String> {
    let mut problems = Vec::new();
    for token in tokens {
        let starts: &[&str] = match token.kind.as_str() {
            "Comment" => &["--", "//", "/*", "# ", "#!"],
            "StringLiteral" => &["'", "\u{2018}", "x'", "X'", "b'", "B'"],
            "QuotedIdentifier" => &["`", "\"", "\u{201c}"],
            "HereDoc" => &["$"],
            _ => &[],
        };
        match class_of(&token.kind) {
            None => problems.push(format!("the token type {} is not known", token.kind)),
            Some(Class::Error) if token.kind == "ErrorMaxQuerySizeExceeded" => {
                problems.push("the server found the SQL too large".to_string());
            }
            Some(Class::Comment | Class::Opener) => {
                let text = text_of(sql, token).unwrap_or_default();
                if !starts.iter().any(|start| text.starts_with(start)) {
                    problems.push(format!(
                        "a {} token starts with {:?}, which the splitter does not know",
                        token.kind,
                        text.chars().take(2).collect::<String>()
                    ));
                }
            }
            Some(_) => {}
        }
    }
    problems
}

/// Whether the server refuses a hex or binary literal such as `x'4;1'` in the text. It reads such
/// a literal as one token, and answers any content other than digits with an error token that runs
/// to the end of the SQL, so its tokens cannot be compared with the splitter's. The splitter
/// reads the letter as a word and the rest as a string, which cuts at the same places in every
/// text that the server accepts, because a literal holds only digits there.
pub(super) fn has_refused_literal(sql: &str, tokens: &[ServerToken]) -> bool {
    tokens.iter().any(|token| {
        token.kind == "ErrorSingleQuoteIsNotClosed"
            && text_of(sql, token).is_some_and(|text| {
                ["x'", "X'", "b'", "B'"]
                    .iter()
                    .any(|prefix| text.starts_with(prefix))
            })
    })
}

/// The error that the splitter must give, if the server's tokens hold an error token that the
/// splitter refuses. The first such token decides.
fn first_error(sql: &str, tokens: &[ServerToken]) -> Option<SourceError> {
    for token in tokens {
        if class_of(&token.kind) != Some(Class::Error) {
            continue;
        }
        let Some(character) = sql.get(token.begin..).and_then(|rest| rest.chars().next()) else {
            continue;
        };
        let line = 1 + sql[..token.begin].matches('\n').count();
        let problem = match character {
            '\'' | '\u{2018}' => TextProblem::UnclosedString,
            '`' | '"' | '\u{201c}' => TextProblem::UnclosedQuotedName,
            '/' => TextProblem::UnclosedBlockComment,
            '#' => TextProblem::UnexpectedCharacter { character },
            character if character.is_ascii_control() || !character.is_ascii() => {
                TextProblem::UnexpectedCharacter { character }
            }
            _ => continue,
        };
        return Some(error_in_probe(line, problem));
    }
    None
}

/// The error that the splitter gives for a problem in the SQL of a probe.
pub(super) fn error_in_probe(line: usize, problem: TextProblem) -> SourceError {
    SourceError::BadText {
        file: PROBE_FILE.to_string(),
        line,
        problem,
    }
}

/// What the splitter must give for a probe, as the server's tokens say: an error, or the
/// statements found by cutting at each semicolon token. `white_space` is every character that the
/// server reads as white space, so that the white space that a comment token swallows at the end
/// of a statement is removed the way the format says.
pub(super) fn reading(
    sql: &str,
    tokens: &[ServerToken],
    white_space: &BTreeSet<char>,
) -> Result<Vec<String>, SourceError> {
    if let Some(error) = first_error(sql, tokens) {
        return Err(error);
    }
    let mut statements = Vec::new();
    for piece in tokens.split(|token| class_of(&token.kind) == Some(Class::Semicolon)) {
        let is_not_white_space =
            |token: &&ServerToken| class_of(&token.kind) != Some(Class::WhiteSpace);
        let (Some(first), Some(last)) = (
            piece.iter().find(is_not_white_space),
            piece.iter().rev().find(is_not_white_space),
        ) else {
            continue;
        };
        if piece.iter().all(|token| {
            matches!(
                class_of(&token.kind),
                Some(Class::WhiteSpace | Class::Comment)
            )
        }) {
            continue;
        }
        let text = sql.get(first.begin..last.end).unwrap_or_default();
        statements.push(
            text.trim_end_matches(|c| white_space.contains(&c))
                .to_string(),
        );
    }
    Ok(statements)
}
