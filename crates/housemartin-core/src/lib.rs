//! The rules of housemartin, with no input or output. The core takes file names, bytes and the rows
//! of a ledger from the caller, so a binary can run it at compile time and a port can wrap it. It
//! reads a source and its settings, and gives each migration its checksum and the statements of
//! its up and of its down. It also reads a ledger and works out what its rows say about each
//! migration.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

mod error;
mod ledger;
mod migration;
mod settings;
mod source;

pub use error::{SourceError, TextProblem};
pub use ledger::{
    Applied, AttemptStatement, LedgerError, LedgerRow, LedgerState, MigrationState, Section,
    StatementState,
};
pub use migration::{Checksum, Down, Migration, Statement, Version};
pub use settings::{FormatVersion, Numbering, Settings};
pub use source::Source;
