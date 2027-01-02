//! Schema migrations for ClickHouse. This crate builds a source into a program with [`source!`] or
//! reads one from a folder with [`read_folder`], carries out an `up`, a `down`, an adopt or a
//! rebuild on one server or a named cluster, marks a target as disposable or protected,
//! records a person's resolve, clears a stale lock, reads the status and the history of a target
//! and makes a dry run of an `up`, `down` or adopt: it reads the files and talks to the server, and
//! the rules for a source, a ledger, a plan and a resolve come from the core, which it re-exports.
//!
//! A whole program, with Tokio as its async runtime (the features `macros` and `rt-multi-thread`
//! of `tokio`, checked with version 1.55.0 on 23 December 2026):
//!
//! ```no_run
//! use std::process::ExitCode;
//!
//! use housemartin::UpCommand;
//! use housemartin::clickhouse::Client;
//!
//! #[tokio::main]
//! async fn main() -> ExitCode {
//!     if let Err(error) = migrate().await {
//!         eprintln!("{error}");
//!         return ExitCode::FAILURE;
//!     }
//!     ExitCode::SUCCESS
//! }
//!
//! async fn migrate() -> Result<(), Box<dyn std::error::Error>> {
//!     let client = Client::default().with_url("http://localhost:8123");
//!     let source = housemartin::read_folder("migrations")?;
//!
//!     let plan = housemartin::runner!(client, source)
//!         .up(UpCommand::All)
//!         .await?;
//!
//!     for migration in plan.migrations() {
//!         println!("applied {}", migration.name());
//!     }
//!     Ok(())
//! }
//! ```
//!
//! Its `main` prints the error's message and ends with a failure status, because a program that
//! returns an error from `main` prints its debug form, and the message is the part that says what
//! to do. (Checked with Rust 1.99.1 on 23 December 2026, in the source of its standard library.)
//! [`read_folder`] returns a [`FolderError`] and `up` a [`RunError`]: call `kind()` on either,
//! before `?` puts it in the `Box`, for the error's stable name, such as `locked`.
//!
//! [`source!`] puts the migrations into the program itself: it reads the folder when the program is
//! compiled, so the folder does not have to travel with the program, and an error of the source
//! stops the compile. Two things change. The line that reads the folder becomes this one, with no
//! `?`, because the expression is a `Source` and not a `Result`:
//!
//! ```text
//! let source = housemartin::source!("migrations");
//! ```
//!
//! A new migration is a file that is added, and Cargo does not by itself compile a program again
//! for an added file. So the package also gets the file `build.rs`, beside its manifest:
//!
//! ```text
//! fn main() {
//!     println!("cargo::rerun-if-changed=migrations");
//! }
//! ```
//!
//! Without it, Cargo compiles the program again after the text of a file changes and after a file
//! is removed, and not after a file is added, in the folder or in a new subfolder of it. With it,
//! Cargo compiles the program again after each of the four. (Checked by compiling a program with
//! Cargo 1.99.1 on 23 December 2026.)
//!
//! [`source!`] takes a relative path from the folder of the package's manifest, and
//! [`read_folder`] takes one from the folder that the program runs in. Stay with [`read_folder`]
//! when the folder is chosen when the program runs.
//!
//! With the feature `cli`, which is off by default, `command_line!` gives a program with a built-in
//! source the commands of the standalone tool that work on such a source. It is the program's whole
//! `main`. The feature also brings TLS, so that the commands can use an `https://` address.

#![forbid(unsafe_code)]

mod built_in;
#[cfg(feature = "cli")]
mod command_line;
mod folder;
mod run;

/// The official ClickHouse client. A program builds its client from here, so that it uses the version
/// that this library uses.
pub use clickhouse;
pub use folder::{FolderError, read_folder};
pub use housemartin_core::*;
pub use run::{
    History, HistoryRow, InvalidLedgerRevision, LedgerRevision, LockHolder, Mark, PreparedDown,
    RequestError, Resolution, RunError, Runner, StatementWithNoOutcome, Status,
};

/// `housemartin::runner!(client, source)` makes a [`Runner`] whose build names the calling
/// program: the package name, a space and the package version of the crate that calls the macro,
/// taken when that crate is compiled.
///
/// Use [`Runner::new`] to give a build text of your own.
#[macro_export]
macro_rules! runner {
    ($client:expr, $source:expr $(,)?) => {
        $crate::Runner::new(
            $client,
            $source,
            concat!(env!("CARGO_PKG_NAME"), " ", env!("CARGO_PKG_VERSION")),
        )
    };
}

/// `housemartin::source!("migrations")` is the [`Source`] of the folder `migrations`, read when the
/// program is compiled. Every file of the folder goes into the program, also a file that is not a
/// migration, so the program reads no file when it runs and the folder does not have to travel with
/// it. The macro reads the subfolders too, and a file in one is a compile error, because the format
/// keeps every file of a source directly in the source folder.
///
/// ```
/// let source = housemartin::source!("migrations");
///
/// assert_eq!(source.migrations()[0].name(), "create_trades");
/// ```
///
/// A new migration is a file that is added, and Cargo does not by itself compile the program again
/// for an added file. So add this file to your package as `build.rs`, beside its manifest, with the
/// folder that you give to the macro:
///
/// ```text
/// fn main() {
///     println!("cargo::rerun-if-changed=migrations");
/// }
/// ```
///
/// Without it, Cargo compiles the program again after the text of a file changes and after a file is
/// removed, and not after a file is added, in the folder or in a new subfolder of it. With it,
/// Cargo compiles the program again after each of the four. A package that already has a build
/// script adds the `println!` line to that script. If this is the script's first line that starts
/// with `cargo::rerun-if`, also give it a `cargo::rerun-if-changed` line for each other path that
/// it reads: Cargo then no longer compiles the program again after every change in the package.
/// (Checked by compiling a program with Cargo 1.99.1 on 23 December 2026.)
///
/// The macro takes one string literal, the path of the folder. A relative path is taken from the
/// folder of the calling package's manifest, and an absolute path is used as given.
/// [`read_folder`] differs: it takes a relative path from the folder that the program runs in.
///
/// Every error of reading the folder and every error of the source is a compile error at the call,
/// with the error's message. So this does not compile:
///
/// ```compile_fail
/// let source = housemartin::source!("no-such-folder");
/// ```
///
/// The files are checked again each time the expression runs, so a program makes its source one
/// time. The expression panics only when `housemartin` and its macro crate, `housemartin-macros`,
/// are not of one release. `housemartin` asks for exactly its own version of that crate, so this
/// does not happen unless a manifest puts other code in the place of one of the two.
#[macro_export]
macro_rules! source {
    ($folder:literal $(,)?) => {
        $crate::__private::source!($crate $folder)
    };
}

/// `housemartin::command_line!(source)` is the whole `main` of a program with a built-in source: it
/// does what the program's arguments ask for, prints the result and gives the
/// [`std::process::ExitCode`] to end with. The standalone tool `housemartin` is the same code, with
/// the source read from a folder.
///
/// The macro needs the feature `cli`, which is off by default, so a program that only calls the
/// library compiles no parser. A program turns it on in its manifest, with `features = ["cli"]` in
/// its line for `housemartin`.
///
/// ```no_run
/// fn main() -> std::process::ExitCode {
///     housemartin::command_line!(housemartin::source!("migrations"))
/// }
/// ```
///
/// Such a program has these commands and options:
///
/// - `check` says that the source is sound and how many migrations it holds. It needs no server.
/// - `status` shows what is applied, what is pending and who holds the lock, as text or, with
///   `--json`, as one JSON object. It changes nothing.
/// - `history` shows every row of the ledger in order, as text or, with `--json`, as one JSON
///   object. Both leave out the statement text, the stored downs and the messages, and
///   `--details` adds them. It changes nothing.
/// - `up` applies the pending migrations, with `--to <version>` only up to that version.
/// - `down <count>` reverts that many migrations, and `down --to <version>` every one above that
///   version. It prints its plan and asks, unless the target is disposable; only `yes` goes on.
///   `--yes` goes on with no question, which a script needs: with no terminal to ask on, a `down`
///   that would ask is refused.
/// - `up` and `down` take `--dry-run`, which prints each statement that would be sent and changes
///   nothing, and `--label <text>`, which every row of the run holds in the ledger.
/// - `adopt --to <version>` records the migrations up to that version as applied and runs none. It
///   asks as `down` does, but on every target, and takes `--yes`, `--dry-run` and `--label <text>`.
/// - `resolve` records whether a statement ran, after checking the target:
///   `resolve --migration <version> --section <up|down> --statement <position> --at <UUID:LAST>` with `--ran` or
///   `--not-run`, and `--label <text>` for a label on the row. It sends no statement of a migration.
/// - `unlock` clears a stale lock after a person verifies that the run and its requests
///   have stopped. It shows the lock and asks. `--since "<time>"` names it and asks nothing;
///   a script gets that time from the person who looked.
///   `--label <text>` gives a label for the row.
/// - `mark disposable` lets `down` revert with no question and allows `rebuild`. `mark protected`
///   takes both back. The first asks on every target. Both take `--yes` and `--label <text>`.
/// - `rebuild` reverts every applied migration and applies every migration again, in one run. It
///   is refused unless the target is disposable, asks nothing and takes `--label <text>`.
/// - `--help` describes the program, or a command when it follows one.
/// - `--version` prints the build: the package name and the package version of the crate that calls
///   the macro, taken when that crate is compiled, as with [`runner!`].
///
/// It has no `--source` and no `new`: its source is inside the program, and `new` writes a file
/// into a source folder.
///
/// A command that needs a server takes these options, in this program and in the standalone tool.
/// A flag wins over its variable.
///
/// - `--url <address>`, the variable `HOUSEMARTIN_URL`, else `http://localhost:8123`. The address
///   starts with `http://` or `https://`. An `https://` address is spoken to over TLS with the root
///   certificates of the system. An address that holds a user name or a password is refused, and
///   so is one whose query holds anything but a database.
/// - `--user <name>`, the variable `HOUSEMARTIN_USER`.
/// - `--database <name>`, the variable `HOUSEMARTIN_DATABASE`.
/// - `--cluster <name>`, the variable `HOUSEMARTIN_CLUSTER`, as [`Runner::with_cluster`].
/// - The password is never a flag. It is the variable `HOUSEMARTIN_PASSWORD`, or with
///   `--ask-password` the answer to a question on the terminal, which does not show what is typed.
///
/// A result goes to standard output. An error goes to standard error as
/// `error (<kind>): <message>`, where the kind is the error's stable name. After some errors a hint
/// follows on standard error, with each command to type next. The text of `status` can give a hint
/// too, under a lock that is held and under a statement that waits for a person. A hint is for
/// people: a program reads the kind and never the hint. The status is 0 when the command did what
/// was asked, 1 when it was refused or failed and 2 when it was typed wrong.
#[cfg(feature = "cli")]
#[macro_export]
macro_rules! command_line {
    ($source:expr $(,)?) => {
        $crate::__private::CommandLine::with_built_in_source(
            $source,
            concat!(env!("CARGO_PKG_NAME"), " ", env!("CARGO_PKG_VERSION")),
        )
        .run_as_process()
    };
}

/// What the code that a macro of this library writes calls, and what the standalone tool calls. It
/// is not part of the interface and may change in any release.
#[doc(hidden)]
pub mod __private {
    pub use super::built_in::built_in_source;
    #[cfg(feature = "cli")]
    pub use super::command_line::{CommandLine, Environment, Terminal};
    pub use housemartin_macros::source;
}
