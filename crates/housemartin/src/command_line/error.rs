//! Why a command was refused or failed, and the one place that turns that into the line a person
//! reads and the status.

use std::fmt;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use crate::FolderError;

#[derive(Debug, thiserror::Error)]
pub(super) enum CommandLineError {
    #[error(transparent)]
    Folder(#[from] FolderError),
    #[error(
        "the name `{name}` holds no ASCII letter or digit, so no file name can be made from it; the name of a migration is lowercase letters `a` to `z`, digits and underscores, and starts with a letter or a digit: give a name such as \"add trades table\", which becomes `add_trades_table`"
    )]
    BadMigrationName { name: String },
    #[error(
        "version {version} is taken by `{file}`; with timestamp numbering the version of a new migration is the time in UTC to the second, so run the command again"
    )]
    VersionTaken { version: u64, file: String },
    #[error(
        "could not create the source folder `{}`; give a path where the program may create a folder: {error}",
        .path.display()
    )]
    FolderNotCreated { path: PathBuf, error: io::Error },
    #[error(
        "could not write the new migration file `{}`; nothing is overwritten, so if something stands at that path, move it away; if the name is too long, give a shorter one; and make sure that the program may write in the source folder: {error}",
        .path.display()
    )]
    FileNotWritten { path: PathBuf, error: io::Error },
    #[error(
        "could not write the result to standard output; make sure that what reads the output of the program is still open: {error}"
    )]
    OutputNotWritten { error: io::Error },
}

impl CommandLineError {
    /// The error's stable kind name. An error of the folder or of the source keeps its own.
    pub(super) fn kind(&self) -> &'static str {
        match self {
            Self::Folder(error) => error.kind(),
            Self::BadMigrationName { .. } => "bad-migration-name",
            Self::VersionTaken { .. } => "version-taken",
            Self::FolderNotCreated { .. } => "folder-not-created",
            Self::FileNotWritten { .. } => "file-not-written",
            Self::OutputNotWritten { .. } => "output-not-written",
        }
    }
}

pub(super) fn write_result(
    out: &mut dyn Write,
    text: fmt::Arguments<'_>,
) -> Result<(), CommandLineError> {
    // A writer that holds text back reports a failure only when it is flushed.
    out.write_fmt(text)
        .and_then(|()| out.flush())
        .map_err(|error| CommandLineError::OutputNotWritten { error })
}

pub(super) fn report(error: &CommandLineError, err: &mut dyn Write) -> ExitCode {
    // If standard error cannot be written, only the status is left to tell.
    writeln!(err, "error ({}): {error}", error.kind()).ok();
    ExitCode::FAILURE
}
