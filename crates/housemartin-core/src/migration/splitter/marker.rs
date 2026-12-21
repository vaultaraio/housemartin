//! What a marker line looks like. Where a marker may stand is decided when the sections are read.

use super::problem::Problem;
use super::token::{Token, TokenKind, is_white_space};
use crate::error::TextProblem;

/// The line that ends the up of a migration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Marker {
    /// `-- housemartin:down`: the statements that undo the up follow.
    Down,
    /// `-- housemartin:irreversible`: the migration has no down.
    Irreversible,
}

/// Reads a token as a marker. The result is `None` for a token that is not a comment, and for a
/// comment that does not hold `housemartin:`. A comment that holds it and is not exactly a marker,
/// alone on its line, is a problem, so that a mistake such as `-- housemartin:donw` or
/// `--- housemartin:down` is never ignored.
///
/// Warning: a comment with a misspelled name, or with no colon directly after the name, such as
/// `-- housemartn:down` or `-- housemartin :down`, is an ordinary comment. If a right marker
/// follows further down, the SQL between the two is read as part of the up.
pub(super) fn read(text: &str, token: &Token) -> Result<Option<Marker>, Problem> {
    if !matches!(token.kind, TokenKind::LineComment | TokenKind::BlockComment) {
        return Ok(None);
    }
    let comment = token.text(text);
    if !holds_name_and_colon(comment) {
        return Ok(None);
    }
    let marker = match comment.trim_end_matches(is_white_space) {
        "-- housemartin:down" => Marker::Down,
        "-- housemartin:irreversible" => Marker::Irreversible,
        _ => return Err(TextProblem::BadMarker.on_line(token.line)),
    };
    if !is_alone_on_line(text, token) {
        return Err(TextProblem::BadMarker.on_line(token.line));
    }
    Ok(Some(marker))
}

fn holds_name_and_colon(comment: &str) -> bool {
    let name_and_colon = b"housemartin:";
    comment
        .as_bytes()
        .windows(name_and_colon.len())
        .any(|bytes| bytes.eq_ignore_ascii_case(name_and_colon))
}

/// Whether only white space stands before a line comment on its line. Nothing can stand after it,
/// because it runs to the end of the line. Only a line feed ends a line: U+2028 is white space.
fn is_alone_on_line(text: &str, token: &Token) -> bool {
    let before = &text[..token.start];
    let line = before.rsplit_once('\n').map_or(before, |(_, line)| line);
    line.chars().all(is_white_space)
}
