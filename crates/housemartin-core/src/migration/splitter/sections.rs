//! The sections of a migration, its up and its down: the statements of each, and the rules on
//! where a statement or a marker may stand.

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::mem;

use super::marker::Marker;
use super::problem::Problem;
use super::token::{Token, is_white_space};
use crate::error::TextProblem;
use crate::settings::Settings;

/// One SQL statement of a migration, without the semicolon that ends it. The white space around it
/// is removed, and everything inside it is kept as written, comments included.
///
/// The text may end inside a line comment, as in `SELECT 1 -- note`. Never add text after it,
/// such as a `FORMAT` clause or settings, because the comment would swallow the added text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Statement {
    text: String,
}

impl Statement {
    /// The text of the statement.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    fn from_piece(piece: &str) -> Self {
        Self {
            text: piece.trim_matches(is_white_space).to_string(),
        }
    }
}

/// What undoes a migration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Down {
    /// The statements of the down, in the order they stand in the file. There is always at least
    /// one.
    Statements(Vec<Statement>),
    /// The author marked the migration as having no down.
    Irreversible,
}

/// The up and the down of one migration.
#[derive(Debug)]
pub(crate) struct Sections {
    pub(crate) up: Vec<Statement>,
    pub(crate) down: Down,
}

/// Which section the reader is in. Once the marker is read, it keeps the statements of the up.
#[derive(Debug)]
enum CurrentSection {
    Up,
    /// The down, which starts at the marker on this line.
    Down {
        up: Vec<Statement>,
        marker_line: usize,
    },
    Irreversible {
        up: Vec<Statement>,
    },
}

/// Where the reader stands among the statements of its section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// No statement is open, and one may start.
    BetweenStatements,
    /// A statement has started, and no semicolon has ended it yet.
    InStatement,
    /// The last statement holds data after `VALUES`, so no statement may follow it.
    AfterValues,
}

/// Reads the statements of a migration into its sections, and refuses a statement or a marker
/// where the format allows none. The caller gives it each marker, each significant token other
/// than a top-level semicolon, and the end of each piece, in the order that they stand in the text.
#[derive(Debug)]
pub(super) struct SectionReader {
    is_one_statement_only: bool,
    current_section: CurrentSection,
    /// The statements read so far in the current section.
    statements: Vec<Statement>,
    place: Place,
}

impl SectionReader {
    pub(super) fn new(settings: &Settings) -> Self {
        Self {
            is_one_statement_only: settings.one_statement_per_migration(),
            current_section: CurrentSection::Up,
            statements: Vec::new(),
            place: Place::BetweenStatements,
        }
    }

    /// A marker ends the up, which must hold a statement. Only one marker may come, and no
    /// statement may be open there.
    pub(super) fn read_marker(&mut self, marker: Marker, token: &Token) -> Result<(), Problem> {
        if !matches!(self.current_section, CurrentSection::Up) {
            return Err(TextProblem::DuplicateMarker.on_line(token.line));
        }
        if self.place == Place::InStatement {
            return Err(TextProblem::MarkerInStatement.on_line(token.line));
        }
        if self.statements.is_empty() {
            return Err(TextProblem::EmptyUp.on_line(token.line));
        }
        let up = mem::take(&mut self.statements);
        self.place = Place::BetweenStatements;
        self.current_section = match marker {
            Marker::Down => CurrentSection::Down {
                up,
                marker_line: token.line,
            },
            Marker::Irreversible => CurrentSection::Irreversible { up },
        };
        Ok(())
    }

    /// The first significant token of a piece starts a statement. The later ones change nothing.
    pub(super) fn read_significant(&mut self, token: &Token) -> Result<(), Problem> {
        if self.place == Place::InStatement {
            return Ok(());
        }
        if matches!(self.current_section, CurrentSection::Irreversible { .. }) {
            return Err(TextProblem::StatementAfterIrreversible.on_line(token.line));
        }
        if self.is_one_statement_only && !self.statements.is_empty() {
            return Err(TextProblem::SecondStatement.on_line(token.line));
        }
        if self.place == Place::AfterValues {
            return Err(TextProblem::StatementAfterValues.on_line(token.line));
        }
        self.place = Place::InStatement;
        Ok(())
    }

    /// A semicolon, or the end of the text, ends the piece. It holds a statement only if a
    /// significant token was read in it.
    pub(super) fn end_piece(&mut self, piece: &str, has_data_after_values: bool) {
        if self.place != Place::InStatement {
            return;
        }
        self.statements.push(Statement::from_piece(piece));
        self.place = if has_data_after_values {
            Place::AfterValues
        } else {
            Place::BetweenStatements
        };
    }

    /// The text has ended. It must have had a marker, and a down must have a statement.
    pub(super) fn finish(self, text: &str) -> Result<Sections, Problem> {
        match self.current_section {
            CurrentSection::Up => {
                let last_line = 1 + text.matches('\n').count();
                Err(TextProblem::MissingMarker.on_line(last_line))
            }
            CurrentSection::Down { marker_line, .. } if self.statements.is_empty() => {
                Err(TextProblem::EmptyDown.on_line(marker_line))
            }
            CurrentSection::Down { up, .. } => Ok(Sections {
                up,
                down: Down::Statements(self.statements),
            }),
            CurrentSection::Irreversible { up } => Ok(Sections {
                up,
                down: Down::Irreversible,
            }),
        }
    }
}
