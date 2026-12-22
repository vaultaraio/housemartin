//! Schema migrations for ClickHouse. This crate carries out an `up` or a `down` on one server:
//! it talks to the server, and every rule of the format comes from the core, which it re-exports.
//!
//! ```no_run
//! use std::collections::BTreeMap;
//!
//! use housemartin::{Source, UpCommand};
//!
//! # async fn example() -> Result<(), Box<dyn std::error::Error>> {
//! let source = Source::read(BTreeMap::from([(
//!     "0001_create_trades.sql".to_string(),
//!     b"CREATE DATABASE market;\n\
//!       CREATE TABLE market.trades (id UInt64) ENGINE = MergeTree ORDER BY id;\n\
//!       -- housemartin:down\n\
//!       DROP DATABASE market;\n"
//!         .to_vec(),
//! )]))?;
//! let client = clickhouse::Client::default().with_url("http://localhost:8123");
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

mod error;
mod run;

pub use error::{LockHolder, RequestError, RunError};
pub use housemartin_core::*;
pub use run::Runner;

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
