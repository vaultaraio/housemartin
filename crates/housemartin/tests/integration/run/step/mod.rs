//! The steps that stand between a command and its statements: the lock, the check of the lock
//! before each row, and the parse check.

mod lock;
mod lock_check;
mod parse_check;
