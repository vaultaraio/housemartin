//! The housemartin command-line tool. This release is a placeholder and has no functionality yet.

#![allow(
    clippy::print_stderr,
    reason = "a command-line tool talks to its user on standard error"
)]

use std::process::ExitCode;

fn main() -> ExitCode {
    eprintln!("housemartin is not released yet. This version is a placeholder.");
    ExitCode::FAILURE
}
