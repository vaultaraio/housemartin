//! The tokens of a migration's text. A ClickHouse server may cut a text into other tokens, but it
//! must find the same top-level semicolons, so every construct that can hold one is one token here.

use super::problem::Problem;
use crate::error::TextProblem;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TokenKind {
    WhiteSpace,
    LineComment,
    BlockComment,
    String(Quote),
    QuotedName(Quote),
    Heredoc,
    Word,
    Number,
    Semicolon,
    /// One character that holds no semicolon and starts no construct, such as `(` or `,`. The pair
    /// `\G` is one token too, held as its backslash.
    Other(char),
}

impl TokenKind {
    /// Whether the token is part of the SQL, which white space and comments are not.
    pub(super) fn is_significant(self) -> bool {
        !matches!(
            self,
            Self::WhiteSpace | Self::LineComment | Self::BlockComment
        )
    }

    /// How deep inside brackets the text is after a token of this kind: each `(`, `[` and `{`
    /// opens one level, each `)`, `]` and `}` closes one, and the depth never falls below zero.
    pub(super) fn depth_after(self, depth: usize) -> usize {
        match self {
            Self::Other('(' | '[' | '{') => depth + 1,
            Self::Other(')' | ']' | '}') => depth.saturating_sub(1),
            _ => depth,
        }
    }
}

/// Which quotes stand around a string or a quoted name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Quote {
    /// `'`, a backtick or `"`. A backslash and a doubled quote escape inside it.
    Plain,
    /// `‘` and `’`, or `“` and `”`. Nothing escapes inside it.
    Typographic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Token {
    pub(super) kind: TokenKind,
    /// The byte offset where the token starts.
    pub(super) start: usize,
    /// The byte offset where the token ends.
    pub(super) end: usize,
    /// The line where the token starts.
    pub(super) line: usize,
}

impl Token {
    pub(super) fn text<'a>(&self, text: &'a str) -> &'a str {
        &text[self.start..self.end]
    }

    /// Whether this token is the bare word `keyword`, in any ASCII letter case. A string, a quoted
    /// name or a comment that holds the same letters is not.
    pub(super) fn is_word(&self, text: &str, keyword: &str) -> bool {
        self.kind == TokenKind::Word && self.text(text).eq_ignore_ascii_case(keyword)
    }

    /// What a string or a quoted name holds between its quotes, exactly as written.
    pub(super) fn inside<'a>(&self, text: &'a str) -> &'a str {
        let quote_width = match self.kind {
            TokenKind::String(Quote::Typographic) | TokenKind::QuotedName(Quote::Typographic) => {
                TYPOGRAPHIC_QUOTE_LENGTH
            }
            _ => 1,
        };
        &text[self.start + quote_width..self.end - quote_width]
    }
}

/// Reads the tokens of a text one at a time, and stops after the first problem.
pub(super) struct Lexer<'a> {
    text: &'a str,
    position: usize,
    line: usize,
    /// The kind of the last significant token.
    previous: Option<TokenKind>,
}

impl<'a> Lexer<'a> {
    pub(super) fn new(text: &'a str) -> Self {
        Self {
            text,
            position: 0,
            line: 1,
            previous: None,
        }
    }
}

impl Iterator for Lexer<'_> {
    type Item = Result<Token, Problem>;

    fn next(&mut self) -> Option<Self::Item> {
        let rest = &self.text[self.position..];
        let first = rest.chars().next()?;
        let (start, line) = (self.position, self.line);
        let (kind, length) = match read_token(first, rest, self.previous) {
            Ok(read) => read,
            Err(problem) => {
                self.position = self.text.len();
                return Some(Err(problem.on_line(line)));
            }
        };
        self.position += length;
        debug_assert!(
            self.position > start,
            "a token is never empty, or the lexer would never reach the end of the text"
        );
        self.line += rest[..length].matches('\n').count();
        if kind.is_significant() {
            self.previous = Some(kind);
        }
        Some(Ok(Token {
            kind,
            start,
            end: self.position,
            line,
        }))
    }
}

/// Each of the four typographic quotes takes three bytes in UTF-8.
const TYPOGRAPHIC_QUOTE_LENGTH: usize = 3;

/// The kind and the length in bytes of the token that starts with `first`, the first character
/// of `rest`. `previous` is the kind of the last significant token before it.
fn read_token(
    first: char,
    rest: &str,
    previous: Option<TokenKind>,
) -> Result<(TokenKind, usize), TextProblem> {
    Ok(match first {
        c if is_white_space(c) => (TokenKind::WhiteSpace, length_while(rest, is_white_space)),
        '-' if rest.starts_with("--") => line_comment(rest),
        '/' if rest.starts_with("//") => line_comment(rest),
        '#' if rest.starts_with("# ") || rest.starts_with("#!") => line_comment(rest),
        '#' => return Err(TextProblem::UnexpectedCharacter { character: '#' }),
        '/' if rest.starts_with("/*") => (
            TokenKind::BlockComment,
            block_comment_length(rest).ok_or(TextProblem::UnclosedBlockComment)?,
        ),
        '\'' => (
            TokenKind::String(Quote::Plain),
            quoted_length(rest, '\'').ok_or(TextProblem::UnclosedString)?,
        ),
        '`' | '"' => (
            TokenKind::QuotedName(Quote::Plain),
            quoted_length(rest, first).ok_or(TextProblem::UnclosedQuotedName)?,
        ),
        '‘' => (
            TokenKind::String(Quote::Typographic),
            typographic_length(rest, '’').ok_or(TextProblem::UnclosedString)?,
        ),
        '“' => (
            TokenKind::QuotedName(Quote::Typographic),
            typographic_length(rest, '”').ok_or(TextProblem::UnclosedQuotedName)?,
        ),
        '$' => match heredoc_tag(rest) {
            Some(tag) => (
                TokenKind::Heredoc,
                heredoc_length(rest, tag).ok_or(TextProblem::UnclosedHeredoc)?,
            ),
            None => (TokenKind::Word, length_while(rest, is_word_character)),
        },
        'a'..='z' | 'A'..='Z' | '_' => (TokenKind::Word, length_while(rest, is_word_character)),
        '0'..='9' => {
            let length = length_while(rest, is_number_character);
            let (number, after) = rest.split_at(length);
            if after.starts_with("--")
                || after.starts_with('$')
                || is_exponent_sign_without_digit(number, after)
            {
                return Err(TextProblem::AmbiguousNumberEnd);
            }
            (TokenKind::Number, length)
        }
        '.' if !can_precede_dot(previous) && is_dot_number_before_word(rest) => {
            return Err(TextProblem::AmbiguousNumberEnd);
        }
        ';' => (TokenKind::Semicolon, 1),
        // A server starts a new token after the `G`, so `\G$$` opens a heredoc.
        '\\' if rest.starts_with("\\G") => (TokenKind::Other(first), "\\G".len()),
        '!'..='~' | '\u{2212}' => (TokenKind::Other(first), first.len_utf8()),
        other => return Err(TextProblem::UnexpectedCharacter { character: other }),
    })
}

/// The characters that a ClickHouse server reads as white space between tokens. This is not the
/// Unicode White_Space set: that one holds U+1680 and lacks U+200B. CR is left out because the text
/// of a migration never holds one.
pub(super) fn is_white_space(character: char) -> bool {
    matches!(
        character,
        '\t' | '\n' | '\u{b}' | '\u{c}' | ' ' | '\u{85}' | '\u{a0}' | '\u{180e}' | '\u{2000}'
            ..='\u{200d}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{2060}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

fn is_word_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_' || character == '$'
}

fn is_number_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_' || character == '.'
}

/// Whether a number such as `1e` stands before a sign that no digit follows, as in `1e-a`. A server
/// can read the sign and the letters after it as part of the number, so its next token can start
/// later.
fn is_exponent_sign_without_digit(number: &str, after: &str) -> bool {
    number.ends_with(['e', 'E', 'p', 'P'])
        && after.strip_prefix(['+', '-']).is_some_and(|exponent| {
            !exponent.starts_with(|character: char| character.is_ascii_digit())
        })
}

/// Whether a `.` after a token of this kind joins two names or takes an element of a tuple, as in
/// `db.2024_events`. After anything else, a `.` before a digit starts a number such as `.5`.
fn can_precede_dot(previous: Option<TokenKind>) -> bool {
    matches!(
        previous,
        Some(
            TokenKind::Word
                | TokenKind::Number
                | TokenKind::QuotedName(_)
                | TokenKind::Other(')' | ']')
        )
    )
}

/// Whether the text starts with a number such as `.5` or `.5e-3` that a letter or a `$` directly
/// follows. A server ends such a number there, so `.5VALUES` holds the keyword `VALUES`. In a
/// number that starts with a digit, the letters are part of the same token.
fn is_dot_number_before_word(rest: &str) -> bool {
    let after_dot = &rest[1..];
    if !after_dot.starts_with(|character: char| character.is_ascii_digit()) {
        return false;
    }
    let after_digits = after_dot.trim_start_matches(is_digit_or_underscore);
    let after_number = match after_digits.strip_prefix(['e', 'E']) {
        Some(exponent) => exponent
            .strip_prefix(['+', '-'])
            .unwrap_or(exponent)
            .trim_start_matches(is_digit_or_underscore),
        None => after_digits,
    };
    after_number.starts_with(is_word_character)
}

fn is_digit_or_underscore(character: char) -> bool {
    character.is_ascii_digit() || character == '_'
}

fn length_while(text: &str, keep: fn(char) -> bool) -> usize {
    text.find(|character| !keep(character))
        .unwrap_or(text.len())
}

/// A line comment runs up to the next line feed, which is not part of it.
fn line_comment(rest: &str) -> (TokenKind, usize) {
    (
        TokenKind::LineComment,
        rest.find('\n').unwrap_or(rest.len()),
    )
}

/// The length of the block comment at the start of `rest`, or `None` when it is never closed. A
/// `/*` inside it opens a comment that needs its own `*/`.
fn block_comment_length(rest: &str) -> Option<usize> {
    let mut depth = 0_usize;
    let mut characters = rest.char_indices().peekable();
    while let Some((index, character)) = characters.next() {
        match (character, characters.peek().map(|&(_, next)| next)) {
            ('/', Some('*')) => {
                characters.next();
                depth += 1;
            }
            ('*', Some('/')) => {
                characters.next();
                depth -= 1;
                if depth == 0 {
                    return Some(index + "*/".len());
                }
            }
            _ => {}
        }
    }
    None
}

/// The length of the string or the quoted name that starts with `quote` at the start of `rest`, or
/// `None` when it is never closed. A backslash takes the next character with it, and a doubled
/// quote is one quote inside.
fn quoted_length(rest: &str, quote: char) -> Option<usize> {
    let mut characters = rest.char_indices().skip(1).peekable();
    while let Some((index, character)) = characters.next() {
        if character == '\\' {
            characters.next()?;
        } else if character == quote && characters.next_if(|&(_, next)| next == quote).is_none() {
            return Some(index + quote.len_utf8());
        }
    }
    None
}

/// The length of the text that starts with a typographic opening quote and ends at the first
/// `closing` quote, or `None` when there is none. Nothing escapes inside it.
fn typographic_length(rest: &str, closing: char) -> Option<usize> {
    rest[TYPOGRAPHIC_QUOTE_LENGTH..]
        .find(closing)
        .map(|found| TYPOGRAPHIC_QUOTE_LENGTH + found + TYPOGRAPHIC_QUOTE_LENGTH)
}

/// The opening tag of a heredoc at the start of `rest`, such as `$tag$` or `$$`. The shape alone
/// decides: a `$`, then letters, digits and underscores, then a `$`.
fn heredoc_tag(rest: &str) -> Option<&str> {
    let tag_end = 1 + length_while(&rest[1..], |character| {
        character.is_ascii_alphanumeric() || character == '_'
    });
    rest[tag_end..].starts_with('$').then(|| &rest[..=tag_end])
}

/// The length of the heredoc that opens with `tag` at the start of `rest`, or `None` when the
/// same tag does not come again. The search starts after the opening tag, so `$a$a$` has no
/// closing tag.
fn heredoc_length(rest: &str, tag: &str) -> Option<usize> {
    rest[tag.len()..]
        .find(tag)
        .map(|found| tag.len() + found + tag.len())
}
