//! `rebuild` against a real server: what it prints and what it refuses. One test needs no server:
//! the options that a rebuild does not take.

use std::process::ExitCode;

use housemartin::Mark;

use crate::command_line::{
    folder_with, program_of, ran_as, run, run_apart, server_url, tool, two_tables, typed,
    typed_with_folder,
};
use crate::target::Target;

/// What a rebuild that applies both migrations of `two_tables` prints at its end.
const APPLIED: &str = "applied 1 first\napplied 2 second\napplied 2 migrations\n";

async fn mark_disposable(target: &Target) {
    housemartin::runner!(target.client.clone(), target.source(&[]))
        .mark(Mark::Disposable)
        .await
        .unwrap_or_else(|error| panic!("the mark fails: {error}"));
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn rebuild_says_what_it_reverted_and_what_it_applied() {
    let target = Target::new().await;
    let files = two_tables(&target);
    target.up(&files).await;
    mark_disposable(&target).await;
    let before = target.rows().await.len();
    let folder = folder_with("rebuild", &target.ledger, &files);

    let arguments = typed_with_folder(&folder, "rebuild", &["--label", " Again "]);
    let ran = run_apart(tool(), &arguments).await;

    let out = format!(
        "server: {}\nreverted 2 second\nreverted 1 first\nreverted 2 migrations\n{APPLIED}",
        server_url()
    );
    ran_as(&ran, ExitCode::SUCCESS, &out, "");
    let rows = target.rows().await;
    let labels: Vec<&str> = rows[before..]
        .iter()
        .map(|row| row.label.as_str())
        .collect();
    assert_eq!(labels, [" Again "; 12]);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn rebuild_with_nothing_applied_says_so_and_applies_everything() {
    let target = Target::new().await;
    mark_disposable(&target).await;
    let program = program_of(target.source(&two_tables(&target)));

    let ran = run_apart(program, &typed("rebuild", &[])).await;

    let out = format!("server: {}\nnothing to revert\n{APPLIED}", server_url());
    ran_as(&ran, ExitCode::SUCCESS, &out, "");
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn rebuild_of_a_protected_target_prints_the_whole_error() {
    let target = Target::new().await;
    let program = program_of(target.source(&two_tables(&target)));

    let ran = run_apart(program, &typed("rebuild", &[])).await;

    let err = "error (target-protected): the target is protected, so no rebuild can run; if its data may be destroyed, mark it with `mark disposable` on the command line or `Runner::mark` in a program\n";
    ran_as(&ran, ExitCode::FAILURE, "", err);
    assert!(!target.has_table(&target.data, "first").await);
}

#[test]
fn rebuild_takes_no_dry_run_no_yes_and_no_to() {
    for option in ["--dry-run", "--yes", "--to"] {
        let ran = run(&tool(), &["rebuild", option]);

        assert_eq!(ran.status, ExitCode::from(2), "{}", ran.err);
        assert_eq!(ran.out, "");
        assert!(ran.err.contains(&format!("'{option}'")), "{}", ran.err);
    }
}
