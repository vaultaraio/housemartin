//! The splitter: it cuts the text of a migration into its statements, and refuses a text that it
//! cannot cut with certainty.

mod insert;
mod problem;
mod token;
mod values;

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use insert::InsertRules;
use problem::{Problem, ProblemKind};
use token::{Lexer, TokenKind, is_white_space};
use values::ValuesRules;

/// One SQL statement of a migration: the text between two top-level semicolons, with the white
/// space around it removed and everything inside it kept as written, comments included.
///
/// The text may end inside a line comment, as in `SELECT 1 -- note`. Never add text after it,
/// such as a `FORMAT` clause or settings, because the comment would swallow the added text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Statement {
    text: String,
}

impl Statement {
    /// The text of the statement, without the semicolon that ended it.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }
}

/// Cuts the text of a migration at every top-level semicolon. A piece that holds only white
/// space and comments is not a statement, so the result may be empty.
///
/// A statement that holds data after `VALUES` must be the last one: after it only white space,
/// comments and semicolons may come.
///
/// Fails with the first problem met when the text is read from the start.
pub(super) fn split(text: &str) -> Result<Vec<Statement>, Problem> {
    let mut statements = Vec::new();
    let mut insert_rules = InsertRules::default();
    let mut values_rules = ValuesRules::default();
    let mut piece_start = 0;
    let mut has_sql = false;
    let mut is_after_values = false;
    for token in Lexer::new(text) {
        let token = token?;
        if token.kind == TokenKind::Semicolon {
            values_rules.feed(text, &token)?;
            insert_rules.finish(text)?;
            is_after_values |= values_rules.finish();
            if has_sql {
                statements.push(statement_of(&text[piece_start..token.start]));
            }
            piece_start = token.end;
            has_sql = false;
            continue;
        }
        let is_sql = token.kind.is_significant();
        if is_sql && is_after_values {
            return Err(Problem {
                kind: ProblemKind::StatementAfterValues,
                line: token.line,
            });
        }
        values_rules.feed(text, &token)?;
        insert_rules.feed(text, &token)?;
        has_sql |= is_sql;
    }
    insert_rules.finish(text)?;
    if has_sql {
        statements.push(statement_of(&text[piece_start..]));
    }
    Ok(statements)
}

fn statement_of(piece: &str) -> Statement {
    Statement {
        text: piece.trim_matches(is_white_space).to_string(),
    }
}
