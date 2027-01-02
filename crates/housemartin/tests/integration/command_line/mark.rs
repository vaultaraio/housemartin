//! `mark` against a real server: what it asks, what it prints and the row that it writes. One test
//! needs no server: a word that is no mark.

use std::io;
use std::process::ExitCode;

use super::{
    BUILD, folder_with, person, program_of, ran_as, run, run_apart, server_url, tool, typed,
    typed_with_folder,
};
use crate::target::Target;

/// Gives `answer` when `asked` is the one question of a `mark disposable`. Any other question fails
/// with its own text, so that a wrong one shows in the failure of the test.
fn answers(asked: &str, answer: &str) -> io::Result<String> {
    let question = format!(
        "This will mark the target as disposable (its data may then be destroyed: `down` reverts with no question, and `rebuild` is allowed) on the server at {}. Type yes to go on, or anything else to stop: ",
        server_url()
    );
    if asked == question {
        Ok(answer.to_owned())
    } else {
        Err(io::Error::other(asked.to_owned()))
    }
}

/// What a `mark` shows when it ends with this line.
fn shown(line: &str) -> String {
    format!("server: {}\n{line}\n", server_url())
}

const MARKED_DISPOSABLE: &str =
    "marked the target as disposable: `down` reverts with no question, and `rebuild` is allowed";

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn the_answer_yes_marks_the_target_as_disposable_and_says_what_that_allows() {
    let target = Target::new().await;
    let folder = folder_with("mark-yes", &target.ledger, &[]);
    let command_line = tool().with_terminal(person(|asked| answers(asked, "yes")));
    let arguments = typed_with_folder(&folder, "mark", &["disposable", "--label", " Scratch 1 "]);

    let ran = run_apart(command_line, &arguments).await;

    ran_as(&ran, ExitCode::SUCCESS, &shown(MARKED_DISPOSABLE), "");
    let written = target.written_by(BUILD, " Scratch 1 ").await;
    assert_eq!(target.rows().await, [written.row(1, "disposable", 0, "")]);

    let history = run_apart(tool(), &typed_with_folder(&folder, "history", &[])).await;

    assert_eq!(history.status, ExitCode::SUCCESS, "{}", history.err);
    let end = " UTC disposable format=1 user=\"default\" build=\"sample 1.4.2\" label=\" Scratch 1 \" version=0\n";
    assert!(history.out.ends_with(end), "{}", history.out);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn any_other_answer_marks_nothing() {
    let target = Target::new().await;
    let command_line =
        program_of(target.source(&[])).with_terminal(person(|asked| answers(asked, "y")));

    let ran = run_apart(command_line, &typed("mark", &["disposable"])).await;

    let out = format!("server: {}\n", server_url());
    let err = "error (not-confirmed): the answer `y` is not `yes`, so nothing was changed; to go on, run the command again and answer `yes`, or give `--yes` to go on with no question\n";
    ran_as(&ran, ExitCode::FAILURE, &out, err);
    assert!(!target.has_database(&target.ledger).await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn without_a_terminal_and_without_yes_mark_disposable_is_refused() {
    let target = Target::new().await;
    let folder = folder_with("mark-no-terminal", &target.ledger, &[]);

    let ran = run_apart(tool(), &typed_with_folder(&folder, "mark", &["disposable"])).await;

    let out = format!("server: {}\n", server_url());
    let err = "error (confirmation-needed): the command asks before it changes the target, and standard input is not a terminal, so no one can answer and nothing was changed; run the command from a terminal, or give `--yes` to go on with no question\n";
    ran_as(&ran, ExitCode::FAILURE, &out, err);
    assert!(!target.has_database(&target.ledger).await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn mark_protected_asks_nothing_and_says_that_the_target_is_protected() {
    let target = Target::new().await;
    let source = target.source(&[]);

    let marked = run_apart(
        program_of(source.clone()),
        &typed("mark", &["disposable", "--yes"]),
    )
    .await;
    let protected = run_apart(program_of(source), &typed("mark", &["protected"])).await;

    ran_as(&marked, ExitCode::SUCCESS, &shown(MARKED_DISPOSABLE), "");
    let line =
        "marked the target as protected: `down` asks before it reverts, and `rebuild` is refused";
    ran_as(&protected, ExitCode::SUCCESS, &shown(line), "");
    let written = target.written_by(BUILD, "").await;
    assert_eq!(
        target.rows().await,
        [
            written.row(1, "disposable", 0, ""),
            written.row(2, "protected", 0, "")
        ]
    );
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_mark_that_is_already_there_says_so_and_writes_no_row() {
    let target = Target::new().await;
    let source = target.source(&[]);
    let program = || program_of(source.clone());

    let protected = run_apart(program(), &typed("mark", &["protected"])).await;

    let line = "the target is already protected; no row was written";
    ran_as(&protected, ExitCode::SUCCESS, &shown(line), "");
    assert_eq!(target.rows().await, []);

    let disposable = typed("mark", &["disposable", "--yes"]);
    let marked = run_apart(program(), &disposable).await;
    let again = run_apart(program(), &disposable).await;

    ran_as(&marked, ExitCode::SUCCESS, &shown(MARKED_DISPOSABLE), "");
    let line = "the target is already disposable; no row was written";
    ran_as(&again, ExitCode::SUCCESS, &shown(line), "");
    assert_eq!(target.kinds().await, ["disposable"]);
}

#[test]
fn a_word_that_is_no_mark_is_wrong_usage() {
    let ran = run(&tool(), &["mark", "maybe"]);

    assert_eq!(ran.status, ExitCode::from(2), "{}", ran.err);
    assert_eq!(ran.out, "");
    assert!(ran.err.contains("'maybe'"), "{}", ran.err);
}
