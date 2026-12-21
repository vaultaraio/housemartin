//! The rules for data after `FORMAT` in an INSERT. A server reads such data by the rules of its
//! format, so a semicolon in it is data and no splitter can find where it ends. These rules refuse
//! the data before it is read.

use super::problem::{Problem, ProblemKind};
use super::token::{Token, TokenKind, is_white_space};

/// How far the reader is in the head of an INSERT, which is the part from `INTO` up to its body.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Stage {
    /// No head is being read.
    #[default]
    Outside,
    /// `INTO` is read. The word `TABLE` may come next.
    AfterInto,
    /// A table name or the word `FUNCTION` comes next.
    Table,
    /// `FUNCTION` is read. A function name or `(` comes next.
    AfterFunction,
    /// A name after `FUNCTION` is read and held back. It is the function only if `(` follows.
    /// Otherwise the body starts at the name.
    FunctionName(Token),
    /// The insert table is read. A `.` and a second name may come next.
    AfterTable,
    /// A `.` after the insert table is read. A name must follow.
    AfterDot,
    /// A column list in parentheses may come next.
    Columns,
    /// The arguments of the function are being skipped. They end where the depth falls to `depth`.
    SkipFunctionCall { depth: usize },
    /// The column list is being skipped. It ends where the depth falls to `depth`.
    SkipColumns { depth: usize },
    /// The word `SETTINGS` may come next.
    Settings,
    /// The `SETTINGS` clause is being read. A word such as `SELECT` ends it and starts the body, but
    /// not while `needs_more` says that a name or a value must still come.
    SettingsClause { needs_more: bool },
}

/// The rules for the INSERTs of one statement. Give it every token of the statement in order,
/// then call [`InsertRules::finish`] at the end of the statement.
#[derive(Debug, Default)]
pub(super) struct InsertRules {
    stage: Stage,
    /// How many `(`, `[` and `{` are open.
    depth: usize,
    /// The last token that was neither white space nor a comment.
    previous: Option<Token>,
    /// Where the last name of the insert table starts, so that a table named `input` is not a call
    /// to `input`.
    insert_table_start: Option<usize>,
    /// The statement has an `INSERT INTO`.
    has_insert: bool,
    /// The depth where the last `INSERT INTO` stands. It is 1 in `EXPLAIN AST (INSERT ...)`, where a
    /// server still reads what follows the format name as data.
    insert_depth: usize,
    /// The line of a call to `input` read before the first `INSERT INTO`.
    input_call_line: Option<usize>,
    /// A format body was found, which starts with none of `VALUES`, `SELECT` and `WITH`. From there
    /// on, every `FORMAT` outside brackets is checked.
    has_format_body: bool,
    /// The line of a `FORMAT` that is waiting for its name.
    format_line: Option<usize>,
}

impl InsertRules {
    /// Reads the next token of the statement. A problem is returned as soon as it is certain,
    /// and only for a token that the lexer has read without a problem.
    pub(super) fn feed(&mut self, text: &str, token: &Token) -> Result<(), Problem> {
        if token.kind.is_significant() {
            self.read(text, token)
        } else {
            Ok(())
        }
    }

    /// Ends the statement and starts over for the next one.
    pub(super) fn finish(&mut self, text: &str) -> Result<(), Problem> {
        let mut ended = core::mem::take(self);
        ended.start_body_at_function_name(text);
        ended
            .format_line
            .map_or(Ok(()), |line| Err(data_after_format(line)))
    }

    fn read(&mut self, text: &str, token: &Token) -> Result<(), Problem> {
        if token.kind != TokenKind::Other('(') {
            self.start_body_at_function_name(text);
        }
        if self.format_line.take().is_some() {
            return if is_name(token) {
                check_nothing_follows(text, token)
            } else {
                Err(data_after_format(token.line))
            };
        }
        self.depth = token.kind.depth_after(self.depth);
        let previous = self.previous.replace(*token);
        self.check_input_call(text, token, previous)?;
        if token.is_word(text, "INTO") && previous.is_some_and(|word| word.is_word(text, "INSERT"))
        {
            self.stage = Stage::AfterInto;
            self.has_insert = true;
            self.insert_depth = self.depth;
            return match self.input_call_line {
                Some(line) => Err(data_after_format(line)),
                None => Ok(()),
            };
        }
        self.read_head(text, token);
        self.check_body(text, token);
        Ok(())
    }

    /// A call to `input` reads the data that follows `FORMAT`, so a statement with an INSERT cannot
    /// have one. A call before the `INSERT INTO` is held back, because without an INSERT it is no
    /// problem.
    fn check_input_call(
        &mut self,
        text: &str,
        token: &Token,
        previous: Option<Token>,
    ) -> Result<(), Problem> {
        let Some(name) = previous else {
            return Ok(());
        };
        if token.kind != TokenKind::Other('(')
            || !is_name(&name)
            || !calls_input(text, &name)
            || self.insert_table_start == Some(name.start)
        {
            return Ok(());
        }
        if self.has_insert {
            return Err(data_after_format(name.line));
        }
        self.input_call_line.get_or_insert(name.line);
        Ok(())
    }

    /// Moves through the head of an INSERT: its table, its column list and its settings.
    fn read_head(&mut self, text: &str, token: &Token) {
        loop {
            match self.stage {
                Stage::Outside => {}
                Stage::AfterInto => {
                    self.stage = Stage::Table;
                    if token.is_word(text, "TABLE") {
                        return;
                    }
                    continue;
                }
                Stage::Table => {
                    if token.is_word(text, "FUNCTION") {
                        self.stage = Stage::AfterFunction;
                    } else if is_name(token) {
                        self.insert_table_start = Some(token.start);
                        self.stage = Stage::AfterTable;
                    } else {
                        self.stage = Stage::Columns;
                        continue;
                    }
                }
                Stage::AfterFunction => {
                    if is_name(token) {
                        self.stage = Stage::FunctionName(*token);
                    } else if token.kind == TokenKind::Other('(') {
                        self.stage = Stage::SkipFunctionCall {
                            depth: self.depth - 1,
                        };
                    } else {
                        return self.start_body(text, token);
                    }
                }
                Stage::FunctionName(_) => {
                    self.stage = Stage::SkipFunctionCall {
                        depth: self.depth - 1,
                    };
                }
                Stage::AfterTable => {
                    if token.kind == TokenKind::Other('.') {
                        self.stage = Stage::AfterDot;
                    } else {
                        self.stage = Stage::Columns;
                        continue;
                    }
                }
                Stage::AfterDot => {
                    if is_name(token) {
                        self.insert_table_start = Some(token.start);
                        self.stage = Stage::Columns;
                    } else {
                        return self.start_body(text, token);
                    }
                }
                Stage::Columns => {
                    if token.kind == TokenKind::Other('(') {
                        self.stage = Stage::SkipColumns {
                            depth: self.depth - 1,
                        };
                    } else {
                        self.stage = Stage::Settings;
                        continue;
                    }
                }
                Stage::SkipFunctionCall { depth } => {
                    if self.depth <= depth {
                        self.stage = Stage::Columns;
                    }
                }
                Stage::SkipColumns { depth } => {
                    if self.depth <= depth {
                        self.stage = Stage::Settings;
                    }
                }
                Stage::Settings => {
                    if !token.is_word(text, "SETTINGS") {
                        return self.start_body(text, token);
                    }
                    self.stage = Stage::SettingsClause { needs_more: true };
                }
                Stage::SettingsClause { needs_more } => {
                    if !needs_more && self.is_outside_brackets() && ends_settings(text, token) {
                        return self.start_body(text, token);
                    }
                    self.stage = Stage::SettingsClause {
                        needs_more: needs_another_token(token),
                    };
                }
            }
            return;
        }
    }

    /// Starts the body at a name after `FUNCTION` that was held back, because no `(` follows it.
    fn start_body_at_function_name(&mut self, text: &str) {
        if let Stage::FunctionName(name) = self.stage {
            self.start_body(text, &name);
            self.check_body(text, &name);
        }
    }

    /// The head has ended, and `token` is the first token of the body. A body that starts with
    /// `VALUES`, `SELECT` or `WITH` holds no data after `FORMAT`. A check that an earlier INSERT
    /// of the statement started stays on.
    fn start_body(&mut self, text: &str, token: &Token) {
        self.stage = Stage::Outside;
        self.has_format_body |= !starts_values_or_select_body(text, token);
    }

    /// In a format body, a `FORMAT` must be followed by a name and nothing else. The rest of such a
    /// body is not modeled, so every `FORMAT` outside brackets counts, wherever it stands.
    fn check_body(&mut self, text: &str, token: &Token) {
        if self.has_format_body && self.is_outside_brackets() && token.is_word(text, "FORMAT") {
            self.format_line = Some(token.line);
        }
    }

    /// Whether no bracket is open that the INSERT itself opened.
    fn is_outside_brackets(&self) -> bool {
        self.depth <= self.insert_depth
    }
}

fn data_after_format(line: usize) -> Problem {
    Problem {
        kind: ProblemKind::InsertFormatData,
        line,
    }
}

fn is_name(token: &Token) -> bool {
    matches!(token.kind, TokenKind::Word | TokenKind::QuotedName(_))
}

/// Whether a `SETTINGS` clause cannot end at this token, as it cannot after a `=`, a `,` or a `.`.
/// The word that comes next is then the name or the value of a setting, even when it is `select`.
fn needs_another_token(token: &Token) -> bool {
    matches!(token.kind, TokenKind::Other(character) if !matches!(character, ')' | ']' | '}'))
}

/// Whether this word ends a `SETTINGS` clause, because the body of the INSERT starts with it.
fn ends_settings(text: &str, token: &Token) -> bool {
    starts_values_or_select_body(text, token) || token.is_word(text, "FORMAT")
}

fn starts_values_or_select_body(text: &str, token: &Token) -> bool {
    ["VALUES", "SELECT", "WITH"]
        .into_iter()
        .any(|keyword| token.is_word(text, keyword))
}

/// Whether a name is `input`, which reads the data after `FORMAT`. A quoted name that holds a
/// backslash is refused too, because the server decodes escapes in it (`\x69nput` is `input`).
fn calls_input(text: &str, name: &Token) -> bool {
    match name.kind {
        TokenKind::QuotedName(_) => {
            let inside = name.inside(text);
            inside.eq_ignore_ascii_case("input") || inside.contains('\\')
        }
        _ => name.text(text).eq_ignore_ascii_case("input"),
    }
}

/// After the format name only white space may come, up to a semicolon or the end of the text.
/// Anything else is data for the server, a comment and a `SETTINGS` clause included.
fn check_nothing_follows(text: &str, name: &Token) -> Result<(), Problem> {
    let after = &text[name.end..];
    match after.find(|character| !is_white_space(character)) {
        Some(offset) if !after[offset..].starts_with(';') => {
            let line = name.line + text[name.start..name.end + offset].matches('\n').count();
            Err(data_after_format(line))
        }
        _ => Ok(()),
    }
}
