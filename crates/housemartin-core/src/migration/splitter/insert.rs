//! The rule on data after `FORMAT`: a `;` in it is data, so no splitter can find where it ends. A
//! server reads it only after a format name in an INSERT, so only white space may follow that name.

use super::problem::Problem;
use super::token::{Token, TokenKind, is_white_space};
use crate::error::TextProblem;

/// The rule on data after `FORMAT` for one statement. Give it every token of the statement in
/// order, then call [`InsertRules::finish`] at the end of the statement.
#[derive(Debug, Default)]
pub(super) struct InsertRules {
    /// The bare word `INSERT` was read in this statement.
    has_insert: bool,
    /// The line of a `FORMAT` that is waiting for the token after it.
    format_line: Option<usize>,
}

impl InsertRules {
    /// Reads the next token of the statement. What follows a format name is checked at the name,
    /// before the lexer reads it, because the lexer can fail on data, such as a lone quote.
    pub(super) fn feed(&mut self, text: &str, token: &Token) -> Result<(), Problem> {
        if !token.kind.is_significant() {
            return Ok(());
        }
        if self.format_line.take().is_some() {
            // A format name is never `(`, so `FORMAT (` is a call to the function `format` or a
            // name before a list.
            return match token.kind {
                TokenKind::Other('(') => Ok(()),
                _ if is_name(token) => check_nothing_follows(text, token),
                _ => Err(TextProblem::InsertFormatData.on_line(token.line)),
            };
        }
        if token.is_word(text, "INSERT") {
            self.has_insert = true;
        } else if self.has_insert && token.is_word(text, "FORMAT") {
            self.format_line = Some(token.line);
        }
        Ok(())
    }

    /// Ends the statement and starts over for the next one.
    pub(super) fn finish(&mut self) -> Result<(), Problem> {
        core::mem::take(self).format_line.map_or(Ok(()), |line| {
            Err(TextProblem::InsertFormatData.on_line(line))
        })
    }
}

fn is_name(token: &Token) -> bool {
    matches!(token.kind, TokenKind::Word | TokenKind::QuotedName)
}

/// After the format name only white space may come, up to a semicolon or the end of the text.
/// A server can read anything else as data, even a comment or a `SETTINGS` clause.
fn check_nothing_follows(text: &str, name: &Token) -> Result<(), Problem> {
    let after = &text[name.end..];
    match after.find(|character| !is_white_space(character)) {
        Some(offset) if !after[offset..].starts_with(';') => {
            let line = name.line + text[name.start..name.end + offset].matches('\n').count();
            Err(TextProblem::InsertFormatData.on_line(line))
        }
        _ => Ok(()),
    }
}
