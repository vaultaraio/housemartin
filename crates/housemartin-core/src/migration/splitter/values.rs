//! The rules for the data after `VALUES`. A server reads that data by the type of each column,
//! which the splitter cannot know. So these rules find where the data starts, because no statement
//! may follow it in its section, and refuse every `;` in it but the one that ends the statement.
//! A statement after that data is refused where the sections are read, because that is a rule on
//! where a statement may stand.

use super::problem::Problem;
use super::token::{Lexer, Token, TokenKind};
use crate::error::TextProblem;

/// The text of a statement up to and including its first word `VALUES` that follows a word
/// `INSERT`: the statement without its data. `None` when the statement holds no data after
/// `VALUES`, or when its tokens cannot be read that far. Both words count in any ASCII letter case,
/// at any depth.
#[must_use]
pub fn without_data_after_values(statement: &str) -> Option<&str> {
    // The search stops at `VALUES`, so a string that is never closed in the data does not matter.
    let mut tokens = Lexer::new(statement).map_while(Result::ok);
    tokens.find(|token| token.is_word(statement, "INSERT"))?;
    let values = tokens.find(|token| token.is_word(statement, "VALUES"))?;
    Some(&statement[..values.end])
}

/// The rules for the data after `VALUES` in one statement. Give it every token of the statement in
/// order, the semicolon that ends it included, then call [`ValuesRules::finish`].
#[derive(Debug, Default)]
pub(super) struct ValuesRules {
    /// How many `(`, `[` and `{` are open, all three counted together. A server may count only the
    /// kind that a value starts with, so for it the value can still be open when this is 0.
    depth: usize,
    /// The bare word `INSERT` was read.
    has_insert: bool,
    /// The bare word `VALUES` was read after an `INSERT`, and the data after it is being read.
    has_data: bool,
}

impl ValuesRules {
    /// Reads the next token of the statement. A problem is returned as soon as the token shows it.
    pub(super) fn feed(&mut self, text: &str, token: &Token) -> Result<(), Problem> {
        self.depth = token.kind.depth_after(self.depth);
        if self.has_data {
            self.check_data(text, token)?;
        } else if token.is_word(text, "INSERT") {
            self.has_insert = true;
        } else if self.has_insert && token.is_word(text, "VALUES") {
            self.has_data = true;
        }
        Ok(())
    }

    /// Ends the statement and starts over for the next one. Tells whether the statement held data
    /// after `VALUES`, in which case no statement may follow it in its section.
    pub(super) fn finish(&mut self) -> bool {
        core::mem::take(self).has_data
    }

    fn check_data(&self, text: &str, token: &Token) -> Result<(), Problem> {
        let is_refused = match token.kind {
            // A server could read a semicolon inside brackets as part of a value, so only the one
            // at depth 0 may end the statement.
            TokenKind::Semicolon => self.depth > 0,
            // Only a string, a quoted name, a comment or a heredoc can hold a `;`.
            _ => token.text(text).contains(';'),
        };
        if is_refused {
            return Err(TextProblem::SemicolonInValues.on_line(token.line));
        }
        Ok(())
    }
}
