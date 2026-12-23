//! Why a command was refused or failed, and the one place that turns that into the line a person
//! reads, with its hint, and the status.

use std::fmt;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use serde::Serialize;

use super::hint::Typed;
use crate::{FolderError, RunError};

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
    #[error(transparent)]
    Run(#[from] RunError),
    #[error(
        "the variable `{name}` holds text that is not UTF-8; set it to text that is, or unset it"
    )]
    VariableNotUtf8 { name: &'static str },
    #[error(
        "the address of the server holds a user name or a password, before its host or in its query; give the address without them, the user name with `--user` or `HOUSEMARTIN_USER`, and the password with `HOUSEMARTIN_PASSWORD` or `--ask-password`, so that no password stays in the history of a shell"
    )]
    CredentialsInAddress,
    #[error(
        "the address `{url}` does not start with `http://` or `https://`; give an address such as `http://localhost:8123`"
    )]
    UnsupportedScheme { url: String },
    #[error(
        "an `https://` address needs the root certificates of the system, and none that can be used was found; install them (in a container image, the package of the certificates), or name a file of certificates in the variable `SSL_CERT_FILE`"
    )]
    NoRootCertificates,
    #[error(
        "`--ask-password` asks on the terminal, and standard input is not one; run the command from a terminal, or give the password in the variable `HOUSEMARTIN_PASSWORD`"
    )]
    NotATerminal,
    #[error(
        "could not read the password from the terminal; run the command again, or give the password in the variable `HOUSEMARTIN_PASSWORD`: {error}"
    )]
    PasswordNotRead { error: io::Error },
    #[error(
        "could not start the runtime that the command needs; make sure that the system can give the program more open files and threads: {error}"
    )]
    RuntimeNotStarted { error: io::Error },
    #[error(
        "the command asks before it changes the target, and standard input is not a terminal, so no one can answer and nothing was changed; run the command from a terminal, or give `{option}` to go on with no question"
    )]
    ConfirmationNeeded { option: String },
    #[error(
        "{}, so nothing was changed; to go on, run the command again and answer `yes`, or give `{option}` to go on with no question",
        match .answer {
            Ok(answer) => format!("the answer `{answer}` is not `yes`"),
            Err(error) => format!("the answer could not be read ({error})"),
        }
    )]
    NotConfirmed {
        answer: io::Result<String>,
        option: String,
    },
    #[error(
        "`--since` names the time `{named}`, and the lock on the target is held since `{held}`, so it is not the lock that was named, and nothing was changed; if the run of that lock is alive, wait for it, and if it is dead, make sure that no run is alive, then give `--since \"{held}\"`"
    )]
    SinceDiffers { named: String, held: String },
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
            Self::Run(error) => error.kind(),
            Self::VariableNotUtf8 { .. } => "variable-not-utf8",
            Self::CredentialsInAddress => "credentials-in-address",
            Self::UnsupportedScheme { .. } => "unsupported-scheme",
            Self::NoRootCertificates => "no-root-certificates",
            Self::NotATerminal => "not-a-terminal",
            Self::PasswordNotRead { .. } => "password-not-read",
            Self::RuntimeNotStarted { .. } => "runtime-not-started",
            Self::ConfirmationNeeded { .. } => "confirmation-needed",
            Self::NotConfirmed { .. } => "not-confirmed",
            Self::SinceDiffers { .. } => "since-differs",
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

pub(super) fn write_json(
    out: &mut dyn Write,
    value: &impl Serialize,
) -> Result<(), CommandLineError> {
    serde_json::to_writer(&mut *out, value).map_err(|error| {
        CommandLineError::OutputNotWritten {
            error: error.into(),
        }
    })?;
    write_result(out, format_args!("\n"))
}

pub(super) fn report(
    error: &CommandLineError,
    typed: Option<&Typed>,
    err: &mut dyn Write,
) -> ExitCode {
    // If standard error cannot be written, only the status is left to tell.
    writeln!(err, "error ({}): {error}", error.kind()).ok();
    if let Some(hint) = typed.and_then(|typed| typed.hint_after(error)) {
        for line in hint.lines() {
            writeln!(err, "{line}").ok();
        }
    }
    ExitCode::FAILURE
}
