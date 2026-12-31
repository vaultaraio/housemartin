//! How a command line is told its server: the address, the user, the database, the password and
//! the cluster, and what is refused before any request.

mod address;
mod cluster;
mod user_database_password;

use std::process::ExitCode;

use super::Ran;

/// One migration that a ledger can hold.
fn one_file() -> [(&'static str, String); 1] {
    let sql = String::from("SELECT 1;\n-- housemartin:irreversible\n");
    [("0001_first.sql", sql)]
}

/// Checks that the command ended with status 0 and printed exactly this.
#[track_caller]
fn printed(ran: &Ran, text: &str) {
    assert_eq!(ran.status, ExitCode::SUCCESS, "{}", ran.err);
    assert_eq!(ran.err, "");
    assert_eq!(ran.out, text);
}

/// The text of a status of a target whose ledger holds nothing of the one file.
fn pending_text(url: &str, ledger: &str) -> String {
    format!(
        "server: {url}\n\
         ledger database: {ledger}\n\
         ledger revision: unavailable\n\
         lock: none\n\
         migrations:\n\
         \x20 1  first  pending\n\
         an up would apply 1 migration\n"
    )
}

/// Checks that the command ended with this kind of error, with nothing on standard output, and
/// gives what it wrote on standard error.
#[track_caller]
fn refused<'a>(ran: &'a Ran, kind: &str) -> &'a str {
    assert_eq!(ran.status, ExitCode::FAILURE, "{}", ran.out);
    assert_eq!(ran.out, "");
    assert!(
        ran.err.starts_with(&format!("error ({kind}): ")),
        "{}",
        ran.err
    );
    &ran.err
}
