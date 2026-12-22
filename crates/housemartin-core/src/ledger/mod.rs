//! Reads the rows of a ledger, which are given as data, and works out what they say about each
//! migration.

mod error;
mod row;
mod state;

pub use error::LedgerError;
pub use row::{LedgerRow, Section, StatementState};
pub use state::{Applied, AttemptStatement, LedgerState, MigrationState};
