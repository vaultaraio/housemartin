//! Runs the library against the outside world: folders of real files and real ClickHouse servers.
//! A test that needs a server is marked as ignored, so a machine with no server leaves it out and
//! says so, and a test of what the library refuses before any request is here beside its feature.

mod built_in;
mod cluster;
mod command_line;
mod folder;
mod relay;
mod run;
mod server;
mod stored_row;
mod target;
mod test_folder;
