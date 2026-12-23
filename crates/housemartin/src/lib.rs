//! Schema migrations for ClickHouse. This crate reads a source from a folder, carries out an `up`
//! or a `down` on one server, records a person's resolve, clears a stale lock and reads the status
//! of a target: it reads the files and talks to the server, and the rules for a source, a ledger,
//! a plan and a resolve come from the core, which it re-exports.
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

#![forbid(unsafe_code)]

mod folder;
mod run;

/// The official ClickHouse client. A program builds its client from here, so that it uses the version
/// that this library uses.
pub use clickhouse;
pub use folder::{FolderError, read_folder};
pub use housemartin_core::*;
pub use run::{LockHolder, RequestError, Resolution, RunError, Runner, Status};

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
