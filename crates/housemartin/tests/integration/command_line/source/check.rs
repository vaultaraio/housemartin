//! `check` says whether a source is sound.

use std::process::ExitCode;

use crate::command_line::hint::{as_written, new_hint};
use crate::command_line::{Ran, SOUND, TestFolder, program, run, tool_in};

#[test]
fn a_sound_source_is_said_to_be_sound_with_the_number_of_its_migrations() {
    let folder = TestFolder::new("sound");
    let checked = |ran: Ran, line: &str| {
        assert_eq!(ran.status, ExitCode::SUCCESS, "{}", ran.err);
        assert_eq!(ran.out, format!("{line}\n"));
        assert_eq!(ran.err, "");
    };

    checked(
        tool_in(&folder.path, &["check"]),
        "the source is sound: 0 migrations",
    );
    folder.write("0001_a.sql", SOUND);
    checked(
        tool_in(&folder.path, &["check"]),
        "the source is sound: 1 migration",
    );
    folder.write("0002_b.sql", SOUND);
    checked(
        tool_in(&folder.path, &["check"]),
        "the source is sound: 2 migrations",
    );
    checked(
        run(&program(), &["check"]),
        "the source is sound: 1 migration",
    );
}

#[test]
fn a_source_with_an_error_is_refused_with_its_kind_and_its_message() {
    let folder = TestFolder::new("not-sound");
    folder.write("0001_a.sql", "SELECT 1;\n");
    let cases = [
        (folder.path.clone(), "missing-marker"),
        (folder.path.join("missing"), "folder-not-read"),
    ];

    for (source, kind) in cases {
        let error = housemartin::read_folder(&source).expect_err("the source has an error");
        assert_eq!(error.kind(), kind);

        let ran = tool_in(&source, &["check"]);

        assert_eq!(ran.status, ExitCode::FAILURE);
        assert_eq!(ran.out, "");
        // Only the folder that cannot be listed has a hint.
        let hint = if kind == "folder-not-read" {
            let written = as_written(&source.to_string_lossy());
            new_hint(&format!(" --source {written}"))
        } else {
            String::new()
        };
        assert_eq!(ran.err, format!("error ({kind}): {error}\n{hint}"));
    }
}
