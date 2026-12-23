//! The one place that touches the terminal, so that a test can answer in the place of a person.

use std::io::{self, IsTerminal, Write};

/// The terminal as the command line uses it. A test gives functions of its own.
#[derive(Debug, Clone, Copy)]
pub struct Terminal {
    /// Whether standard input is a terminal, so that a person can answer.
    pub is_interactive: fn() -> bool,
    /// Writes a question to standard error and reads the line that a person types in answer,
    /// without its line end. It is for a command that asks before it changes a target. At the end
    /// of standard input the answer is the empty text.
    pub ask: fn(&str) -> io::Result<String>,
    /// Writes a question on the terminal and reads the answer without showing what is typed.
    pub ask_hidden: fn(&str) -> io::Result<String>,
}

impl Terminal {
    pub(super) fn of_process() -> Self {
        // No test has a real terminal, so each of these holds as little as it can.
        Self {
            is_interactive: || io::stdin().is_terminal(),
            ask: |question| {
                io::stderr().write_all(question.as_bytes())?;
                io::stdin().lines().next().unwrap_or(Ok(String::new()))
            },
            ask_hidden: |question| rpassword::prompt_password(question),
        }
    }
}
