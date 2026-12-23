//! Schema migrations for ClickHouse. This crate reads a source from a folder, carries out an `up`
//! or a `down` on one server, records a person's resolve and clears a stale lock: it reads the
//! files and talks to the server, and the rules for a source, a ledger, a plan and a resolve come
//! from the core, which it re-exports.
//!
//! ```no_run
//! use housemartin::UpCommand;
//! use housemartin::clickhouse::Client;
//!
//! # async fn example() -> Result<(), Box<dyn std::error::Error>> {
//! let client = Client::default().with_url("http://localhost:8123");
//! let source = housemartin::read_folder("migrations")?;
//!
//! let plan = housemartin::runner!(client, source)
//!     .up(UpCommand::All)
//!     .await?;
//!
//! for migration in plan.migrations() {
//!     println!("applied {}", migration.name());
//! }
//! # Ok(())
//! # }
//! ```

#![forbid(unsafe_code)]

mod folder;
mod run;

/// The official ClickHouse client. A program builds its client from here, so that it uses the version
/// that this library uses.
pub use clickhouse;
pub use folder::{FolderError, read_folder};
pub use housemartin_core::*;
pub use run::{LockHolder, RequestError, Resolution, RunError, Runner};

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
