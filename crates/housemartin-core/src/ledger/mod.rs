//! Reads the rows of a ledger, which are given as data, and works out what they say about each
//! migration.

mod error;
mod kind;
mod row;
mod state;

pub use error::LedgerError;
pub use kind::RowKind;
pub use row::{LedgerRow, StatementState};
pub use state::{Applied, AttemptStatement, LedgerState, MigrationState};
