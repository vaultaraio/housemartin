//! A problem in the text of a migration and its line, before the text is tied to a file.

use alloc::string::ToString;

use crate::error::{SourceError, TextProblem};

/// A problem found while the text of a migration is cut into its sections and statements.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Problem {
    text_problem: TextProblem,
    /// The line that the problem is on. Line 1 is the first line of the text.
    line: usize,
}

impl Problem {
    /// The error for this problem in the text of the file `file`.
    pub(crate) fn in_file(self, file: &str) -> SourceError {
        SourceError::BadText {
            file: file.to_string(),
            line: self.line,
            problem: self.text_problem,
        }
    }
}

impl TextProblem {
    pub(super) fn on_line(self, line: usize) -> Problem {
        Problem {
            text_problem: self,
            line,
        }
    }
}
