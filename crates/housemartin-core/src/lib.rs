//! The rules of housemartin, with no input or output. The core takes file names, bytes and the rows
//! of a ledger from the caller, so a binary can run it at compile time and a port can wrap it. It
//! reads a source and its settings, and gives each migration its checksum and the statements of
//! its up and of its down. It also reads a ledger and works out what its rows say about each
//! migration. From those it makes the plan of an up or of a down: what to send, in order. It also
//! says which statement of a ledger a person may resolve, and it lists every migration of a source
//! and a ledger with its state.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

mod error;
mod ledger;
mod migration;
mod plan;
mod resolve;
mod settings;
mod source;

pub use error::{SessionStatementForm, SourceError, TextProblem};
pub use ledger::{
    Applied, AttemptStatement, LedgerError, LedgerRow, LedgerState, MigrationState, RowKind,
    StatementState,
};
pub use migration::{
    Checksum, Down, Migration, Section, Statement, Version, without_data_after_values,
};
pub use plan::{
    ClosingRow, DownCommand, ListedMigration, ListedState, Listing, Plan, PlanError,
    PlannedMigration, PlannedStatement, UpCommand,
};
pub use resolve::{ResolveError, StatementToResolve};
pub use settings::{FormatVersion, Numbering, Settings};
pub use source::Source;
