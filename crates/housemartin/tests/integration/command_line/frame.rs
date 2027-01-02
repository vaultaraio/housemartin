//! What every command shares: help, the version, wrong usage, output that cannot be written and
//! the one line that gives a program its commands.

use std::process::ExitCode;

use super::{BUILD, TestFolder, program, refusing_output, run, tool};

/// The commands that a help text lists: the first word of each line under `Commands:`.
fn listed_commands(help: &str) -> Vec<&str> {
    help.lines()
        .skip_while(|line| *line != "Commands:")
        .skip(1)
        .take_while(|line| !line.is_empty())
        .filter_map(|line| line.split_whitespace().next())
        .collect()
}

#[test]
fn help_lists_the_commands_and_the_options_of_each_program() {
    let tool_help = run(&tool(), &["--help"]);
    assert_eq!(tool_help.status, ExitCode::SUCCESS);
    assert_eq!(tool_help.err, "");
    assert_eq!(
        listed_commands(&tool_help.out),
        [
            "new", "check", "status", "history", "up", "down", "adopt", "resolve", "unlock",
            "mark", "rebuild"
        ]
    );
    assert!(
        tool_help.out.contains("--source <FOLDER>") && tool_help.out.contains("--version"),
        "{}",
        tool_help.out
    );

    let program_help = run(&program(), &["-h"]);
    assert_eq!(program_help.status, ExitCode::SUCCESS);
    assert_eq!(program_help.err, "");
    assert_eq!(
        listed_commands(&program_help.out),
        [
            "check", "status", "history", "up", "down", "adopt", "resolve", "unlock", "mark",
            "rebuild"
        ]
    );
    assert!(
        !program_help.out.contains("--source"),
        "{}",
        program_help.out
    );

    let tool = tool();
    let program = program();
    for (command_line, command, shows) in [
        (&tool, "new", "<NAME>"),
        (&tool, "check", "--source <FOLDER>"),
        (&program, "check", "--help"),
        (&tool, "status", "--url <ADDRESS>"),
        (&tool, "status", "[default: http://localhost:8123]"),
        (&program, "status", "--ask-password"),
        (&program, "history", "--json"),
        (&tool, "history", "--details"),
        (&tool, "adopt", "--to <VERSION>"),
        (&program, "resolve", "--migration <VERSION>"),
        (&tool, "unlock", "--since <TIME>"),
        (&program, "unlock", "--label <TEXT>"),
        (&tool, "mark", "--yes"),
    ] {
        let help = run(command_line, &[command, "--help"]);
        assert_eq!(help.status, ExitCode::SUCCESS, "{command}");
        assert_eq!(help.err, "", "{command}");
        assert!(
            help.out.contains("Usage: housemartin ")
                && help.out.contains(command)
                && help.out.contains(shows),
            "{command}: {}",
            help.out
        );
    }
}

#[test]
fn version_prints_the_build() {
    for command_line in [tool(), program()] {
        for option in ["--version", "-V"] {
            let ran = run(&command_line, &[option]);

            assert_eq!(ran.status, ExitCode::SUCCESS);
            assert_eq!(ran.out, format!("{BUILD}\n"));
            assert_eq!(ran.err, "");
        }
    }
}

#[test]
fn wrong_usage_ends_with_status_2_and_the_parsers_message() {
    let tool = tool();
    let program = program();
    // Each case: the program, what a person typed and what the message must name.
    let cases: [(_, &[&str], &str); 12] = [
        (&tool, &[], "Commands:"),
        (&program, &[], "Commands:"),
        (&tool, &["status", "--password", "x"], "'--password'"),
        (&tool, &["check", "--url", "x"], "'--url'"),
        (&program, &["--url", "x", "status"], "'--url'"),
        (&tool, &["histroy"], "'histroy'"),
        (&tool, &["help"], "'help'"),
        (&tool, &["new"], "<NAME>"),
        (&tool, &["adopt"], "--to <VERSION>"),
        (&tool, &["mark"], "<MARK>"),
        (&program, &["new", "x"], "'new'"),
        (&program, &["--source", "x", "check"], "'--source'"),
    ];

    for (command_line, typed, named) in cases {
        let ran = run(command_line, typed);

        assert_eq!(ran.status, ExitCode::from(2), "{typed:?}");
        assert_eq!(ran.out, "", "{typed:?}");
        assert!(
            ran.err.contains("Usage:") && ran.err.contains(named),
            "{typed:?}: {}",
            ran.err
        );
    }
}

#[test]
fn output_that_cannot_be_written_is_an_error() {
    let folder = TestFolder::new("output-not-written");
    let mut out = refusing_output(&folder);
    // The result of a command and the text of the parser are written from different places.
    for argument in ["check", "--version"] {
        let mut err = Vec::new();

        let status = program().run(["sample", argument], &mut out, &mut err);

        assert_eq!(status, ExitCode::FAILURE, "{argument}");
        let err = String::from_utf8_lossy(&err);
        assert!(err.starts_with("error (output-not-written): "), "{err}");
    }
}

// The coverage run builds no example (`cargo test --tests`, run by cargo-llvm-cov 0.9.4, checked on
// 23 December 2026), so it cannot run this test.
#[cfg(not(coverage))]
#[test]
fn a_program_with_a_built_in_source_gets_the_commands_from_one_line() {
    // How deep this test program lies differs: `debug/deps/` with Cargo 1.99.1 and
    // `debug/build/<package>/<hash>/out/` with Cargo 1.100.0 (checked on 23 December 2026). Both
    // build the examples into `debug/examples/`, so look upwards until one is found.
    let test_program = std::env::current_exe().expect("a test knows its own path");
    let name = format!("command_line{}", std::env::consts::EXE_SUFFIX);
    let example = test_program
        .ancestors()
        .map(|folder| folder.join("examples").join(&name))
        .find(|path| path.is_file())
        .unwrap_or_else(|| {
            panic!(
                "no folder above {} holds examples/{name}; run the tests of the whole package, for example `cargo test -p housemartin`, because only then does Cargo build the example",
                test_program.display()
            )
        });
    let ran = |argument: &str| {
        let output = std::process::Command::new(&example)
            .args(argument.split(' '))
            .output()
            .unwrap_or_else(|error| panic!("cannot run {}: {error}", example.display()));
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stdout).into_owned(),
        )
    };

    let version = format!("housemartin {}\n", env!("CARGO_PKG_VERSION"));
    assert_eq!(ran("--version"), (Some(0), version));
    let checked = "the source is sound: 1 migration\n".to_owned();
    assert_eq!(ran("check"), (Some(0), checked));
    assert_eq!(ran("new x"), (Some(2), String::new()));
}
