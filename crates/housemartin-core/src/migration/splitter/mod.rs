//! The splitter: it cuts the text of a migration into its up and its down, each into statements.
//! It refuses a text that it cannot cut with certainty, and one that holds a session statement.

mod insert;
mod marker;
mod problem;
mod sections;
mod session;
mod token;
mod values;

use crate::settings::Settings;
use insert::InsertRules;
use problem::Problem;
pub use sections::{Down, Statement};
use sections::{SectionReader, Sections};
use session::SessionRule;
use token::{Lexer, TokenKind};
use values::ValuesRules;
pub use values::without_data_after_values;

/// Cuts the text of a migration into its up and its down. A marker line ends the up. A statement
/// ends at a top-level semicolon, and the last one of the down may end at the end of the text. A
/// piece that holds only white space and comments is not a statement.
///
/// A statement that holds data after `VALUES` must be the last one of its section: after it, only
/// white space, comments and semicolons may come there.
///
/// A session statement, such as a `USE`, is refused.
///
/// Fails with the first problem met when the text is read from the start.
pub(super) fn split(text: &str, settings: &Settings) -> Result<Sections, Problem> {
    let mut reader = SectionReader::new(settings);
    let mut insert_rules = InsertRules::default();
    let mut values_rules = ValuesRules::default();
    let mut session_rule = SessionRule::default();
    let mut piece_start = 0;
    for token in Lexer::new(text) {
        let token = token?;
        if let Some(marker) = marker::read(text, &token)? {
            reader.read_marker(marker, &token)?;
            piece_start = token.end;
            continue;
        }
        if token.kind == TokenKind::Semicolon {
            values_rules.feed(text, &token)?;
            insert_rules.finish()?;
            session_rule.finish()?;
            reader.end_piece(&text[piece_start..token.start], values_rules.finish());
            piece_start = token.end;
            continue;
        }
        if token.kind.is_significant() {
            reader.read_significant(&token)?;
        }
        values_rules.feed(text, &token)?;
        insert_rules.feed(text, &token)?;
        session_rule.feed(text, &token)?;
    }
    insert_rules.finish()?;
    session_rule.finish()?;
    reader.end_piece(&text[piece_start..], values_rules.finish());
    reader.finish(text)
}
