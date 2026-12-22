//! The rule on session statements. Their effect ends with the session, and each statement of a
//! migration is sent with no session, so they would do nothing for the statements after them.

use super::problem::Problem;
use super::token::Token;
use crate::error::{SessionStatementForm, TextProblem};

/// The rule on session statements for one statement. Give it every token of the statement in order,
/// then call [`SessionRule::finish`].
#[derive(Debug, Default)]
pub(super) struct SessionRule {
    first_words: FirstWords,
}

/// What the first significant tokens of the statement are so far. A state that can still become a
/// problem holds the line of the first token.
#[derive(Debug, Clone, Copy, Default)]
enum FirstWords {
    #[default]
    NoToken,
    Set(usize),
    SetDefault(usize),
    Create(usize),
    CreateOr(usize),
    CreateOrReplace(usize),
    /// The statement is not a session statement, and no later token is looked at.
    Settled,
}

impl SessionRule {
    /// Reads the next token of the statement. A problem is returned as soon as the token shows it.
    pub(super) fn feed(&mut self, text: &str, token: &Token) -> Result<(), Problem> {
        if !token.kind.is_significant() {
            return Ok(());
        }
        let is = |keyword| token.is_word(text, keyword);
        self.first_words = match self.first_words {
            FirstWords::NoToken if is("USE") => {
                return Err(refusal(SessionStatementForm::Use, token.line));
            }
            FirstWords::NoToken if is("SET") => FirstWords::Set(token.line),
            FirstWords::NoToken if is("CREATE") => FirstWords::Create(token.line),
            FirstWords::Set(line) if is("DEFAULT") => FirstWords::SetDefault(line),
            FirstWords::SetDefault(_) if is("ROLE") => FirstWords::Settled,
            FirstWords::Set(line) | FirstWords::SetDefault(line) => {
                return Err(refusal(SessionStatementForm::Set, line));
            }
            FirstWords::Create(line) if is("OR") => FirstWords::CreateOr(line),
            FirstWords::CreateOr(line) if is("REPLACE") => FirstWords::CreateOrReplace(line),
            FirstWords::Create(line) | FirstWords::CreateOrReplace(line) if is("TEMPORARY") => {
                return Err(refusal(SessionStatementForm::CreateTemporary, line));
            }
            _ => FirstWords::Settled,
        };
        Ok(())
    }

    /// Ends the statement and starts over for the next one. A statement that ends at `SET` or at
    /// `SET DEFAULT` is refused here, because no later token showed what it is.
    pub(super) fn finish(&mut self) -> Result<(), Problem> {
        match core::mem::take(self).first_words {
            FirstWords::Set(line) | FirstWords::SetDefault(line) => {
                Err(refusal(SessionStatementForm::Set, line))
            }
            _ => Ok(()),
        }
    }
}

fn refusal(form: SessionStatementForm, line: usize) -> Problem {
    TextProblem::SessionStatement { form }.on_line(line)
}

// This test stays: a conformance case compares the kind, the file and the line, and the three
// forms share them, so no case can tell which form a statement was reported as.
#[cfg(test)]
mod tests {
    use alloc::collections::BTreeMap;
    use alloc::string::ToString;

    use crate::{SessionStatementForm, Source, SourceError, TextProblem};

    #[test]
    fn a_session_statement_is_reported_with_its_form() {
        let statements = [
            ("USE analytics;", SessionStatementForm::Use),
            ("SET max_threads = 1;", SessionStatementForm::Set),
            (
                "CREATE TEMPORARY TABLE scratch (id UInt64);",
                SessionStatementForm::CreateTemporary,
            ),
            (
                "CREATE OR REPLACE TEMPORARY TABLE scratch (id UInt64);",
                SessionStatementForm::CreateTemporary,
            ),
        ];
        for (statement, form) in statements {
            let text = [statement, "-- housemartin:irreversible"].join("\n");
            let files = BTreeMap::from([("0001_a.sql".to_string(), text.into_bytes())]);

            assert_eq!(
                Source::read(files).err(),
                Some(SourceError::BadText {
                    file: "0001_a.sql".to_string(),
                    line: 1,
                    problem: TextProblem::SessionStatement { form },
                })
            );
        }
    }
}
