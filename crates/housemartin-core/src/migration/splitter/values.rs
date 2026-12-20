//! The rules for the data after `VALUES`. A server reads that data by the type of each column,
//! which the splitter cannot know. So these rules find where the data starts, because no statement
//! may follow it, and they refuse shapes that a server was seen to read otherwise than the splitter.

use super::problem::{Problem, ProblemKind};
use super::token::{Quote, Token, TokenKind};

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
    /// The line of a `'` string that was the last token read inside the data.
    string_line: Option<usize>,
}

impl ValuesRules {
    /// Reads the next token of the statement. A problem is returned as soon as the token shows it.
    pub(super) fn feed(&mut self, text: &str, token: &Token) -> Result<(), Problem> {
        if let Some(line) = self.string_line.take()
            && matches!(
                token.kind,
                TokenKind::Word | TokenKind::Number | TokenKind::Heredoc
            )
        {
            return Err(problem(ProblemKind::StringFollowedByWord, line));
        }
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
    /// after `VALUES`, in which case no statement may follow it.
    pub(super) fn finish(&mut self) -> bool {
        core::mem::take(self).has_data
    }

    fn check_data(&mut self, text: &str, token: &Token) -> Result<(), Problem> {
        if let Some(kind) = refused_in_data(text, token, self.depth) {
            return Err(problem(kind, token.line));
        }
        if token.kind == TokenKind::String(Quote::Plain) {
            if has_incomplete_hex_escape(token.inside(text)) {
                return Err(problem(ProblemKind::EscapeInValues, token.line));
            }
            self.string_line = Some(token.line);
        }
        Ok(())
    }
}

/// The problem of a token in the data after `VALUES`, if it has one. Inside brackets, a server may
/// read a comment, a quoted name, a heredoc or a typographic string as plain text. A `;` in it can
/// then end the statement early, and a `'` in it can open a string. Between the rows, a server reads
/// these as the splitter does or refuses them.
fn refused_in_data(text: &str, token: &Token, depth: usize) -> Option<ProblemKind> {
    let is_inside_brackets = depth > 0;
    match token.kind {
        // A server may read this semicolon as part of a value, so the statement may not end here.
        TokenKind::Semicolon if is_inside_brackets => Some(ProblemKind::SemicolonInValues),
        TokenKind::LineComment
        | TokenKind::QuotedName(_)
        | TokenKind::Heredoc
        | TokenKind::String(Quote::Typographic)
            if is_inside_brackets =>
        {
            refused_mark(token.text(text))
        }
        // The reader of this data ends a block comment at the first `*/`, so it reads the rest of a
        // comment that nests as more data.
        TokenKind::BlockComment if is_inside_brackets || nests(token.text(text)) => {
            refused_mark(token.text(text))
        }
        _ => None,
    }
}

/// The problem of a token that holds a `;` or a `'`. When it holds both, the `;` is the problem.
fn refused_mark(token_text: &str) -> Option<ProblemKind> {
    if token_text.contains(';') {
        Some(ProblemKind::SemicolonInValues)
    } else if token_text.contains('\'') {
        Some(ProblemKind::QuoteInValues)
    } else {
        None
    }
}

/// Whether a block comment holds another `/*` after its opening one.
fn nests(comment: &str) -> bool {
    comment["/*".len()..].contains("/*")
}

fn problem(kind: ProblemKind, line: usize) -> Problem {
    Problem { kind, line }
}

/// Whether a string holds a `\x` that is not followed by two hexadecimal digits. The reader of
/// the data after `VALUES` takes the two bytes after `\x` whatever they are, so it can end the
/// string at another quote than the splitter does.
fn has_incomplete_hex_escape(inside: &str) -> bool {
    let mut characters = inside.chars();
    while let Some(character) = characters.next() {
        if character == '\\' && characters.next() == Some('x') {
            let mut digits = characters.clone();
            if !(0..2).all(|_| digits.next().is_some_and(|digit| digit.is_ascii_hexdigit())) {
                return true;
            }
        }
    }
    false
}
