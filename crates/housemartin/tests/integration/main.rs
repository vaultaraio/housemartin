//! Runs the library against the outside world: folders of real files and a real ClickHouse server.
//! Each test that needs a server is marked as ignored, so a machine with no server leaves it out and
//! says so.

mod down;
mod failure;
mod folder;
mod lock;
mod parse_check;
mod refusal;
mod resolve;
mod server;
mod target;
mod unlock;
mod up;
