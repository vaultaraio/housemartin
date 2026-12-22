//! Runs the library against a real ClickHouse server. Each test that needs one is marked as ignored,
//! so a machine with no server leaves it out and says so.

mod down;
mod failure;
mod lock;
mod parse_check;
mod refusal;
mod server;
mod target;
mod up;
