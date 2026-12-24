//! The hint for a source folder that cannot be listed, and how a hint quotes a value.

use std::path::Path;
use std::process::ExitCode;

use super::new_hint;
use crate::command_line::{ran_as, run, tool};

/// The `folder-not-read` line of the folder at `path`, as the library gives it.
fn folder_not_read(path: &Path) -> String {
    let Err(error) = housemartin::read_folder(path) else {
        panic!("the folder {} must not be there", path.display());
    };
    format!("error (folder-not-read): {error}\n")
}

#[test]
fn a_value_that_a_shell_would_split_or_change_is_quoted_in_a_hint() {
    // Each pair is a folder that is not there and the way a hint writes it.
    let cases = [
        ("no such folder", "'no such folder'"),
        ("it's not here", r"'it'\''s not here'"),
        ("$missing", "'$missing'"),
        ("missing_./:-@%+,=Az09", "missing_./:-@%+,=Az09"),
    ];

    for (folder, written) in cases {
        let ran = run(&tool(), &["check", "--source", folder]);

        let hint = new_hint(&format!(" --source {written}"));
        let err = folder_not_read(Path::new(folder)) + &hint;
        ran_as(&ran, ExitCode::FAILURE, "", &err);
    }

    // The folder is read before the address is looked at, so nothing is sent, and the hint of
    // `new` must not repeat an address that holds a password.
    let address = "http://someone:a-word@127.0.0.1:1/";
    let ran = run(
        &tool(),
        &["status", "--source", "no-folder", "--url", address],
    );

    let err = folder_not_read(Path::new("no-folder")) + &new_hint(" --source no-folder");
    ran_as(&ran, ExitCode::FAILURE, "", &err);
}
