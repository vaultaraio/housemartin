//! What can be wrong inside the text of a migration, the line where it starts, and the error that
//! it becomes for a file.

use alloc::string::ToString;

use crate::error::SourceError;

/// A problem found while the text of a migration is split into statements.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Problem {
    pub(super) kind: ProblemKind,
    /// The line where the problem starts. Line 1 is the first line of the text.
    pub(super) line: usize,
}

impl Problem {
    /// The error for this problem in the text of the file `file`.
    pub(crate) fn in_file(self, file: &str) -> SourceError {
        let file = file.to_string();
        let line = self.line;
        match self.kind {
            ProblemKind::UnclosedString => SourceError::UnclosedString { file, line },
            ProblemKind::UnclosedQuotedName => SourceError::UnclosedQuotedName { file, line },
            ProblemKind::UnclosedBlockComment => SourceError::UnclosedBlockComment { file, line },
            ProblemKind::UnclosedHeredoc => SourceError::UnclosedHeredoc { file, line },
            ProblemKind::UnexpectedCharacter(character) => SourceError::UnexpectedCharacter {
                file,
                line,
                character,
            },
            ProblemKind::AmbiguousNumberEnd => SourceError::AmbiguousNumberEnd { file, line },
            ProblemKind::InsertFormatData => SourceError::InsertFormatData { file, line },
            ProblemKind::EscapeInValues => SourceError::EscapeInValues { file, line },
            ProblemKind::StatementAfterValues => SourceError::StatementAfterValues { file, line },
            ProblemKind::SemicolonInValues => SourceError::SemicolonInValues { file, line },
            ProblemKind::QuoteInValues => SourceError::QuoteInValues { file, line },
            ProblemKind::StringFollowedByWord => SourceError::StringFollowedByWord { file, line },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ProblemKind {
    UnclosedString,
    UnclosedQuotedName,
    UnclosedBlockComment,
    UnclosedHeredoc,
    UnexpectedCharacter(char),
    AmbiguousNumberEnd,
    InsertFormatData,
    EscapeInValues,
    StatementAfterValues,
    SemicolonInValues,
    QuoteInValues,
    StringFollowedByWord,
}
