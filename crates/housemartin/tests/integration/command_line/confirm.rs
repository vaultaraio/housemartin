//! The question that a command asks before it changes a target, tried through `down`.

use std::io;
use std::process::ExitCode;

use housemartin::__private::Terminal;

use super::down::shown_plan;
use super::up::{ran_as, two_tables, typed_with_folder};
use super::{folder_with, run_apart, server_url, tool};
use crate::target::Target;

/// The one question of a `down` of both migrations.
fn question() -> String {
    format!(
        "This will revert 2 migrations on the server at {}. Type yes to go on, or anything else to stop: ",
        server_url()
    )
}

/// A terminal with a person at it, who answers a question that is shown with `ask`.
fn person(ask: fn(&str) -> io::Result<String>) -> Terminal {
    Terminal {
        is_interactive: || true,
        ask,
        ask_hidden: |question| Err(io::Error::other(question.to_owned())),
    }
}

/// Gives `answer` when `asked` is [`question`]. Any other question fails with its own text, so
/// that a wrong one shows in the failure of the test.
fn answers(asked: &str, answer: io::Result<&str>) -> io::Result<String> {
    if asked == question() {
        answer.map(str::to_owned)
    } else {
        Err(io::Error::other(asked.to_owned()))
    }
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn the_answer_yes_lets_a_down_to_zero_revert_everything() {
    let target = Target::new().await;
    let data = &target.data;
    let files = two_tables(&target);
    target.up(&files).await;
    let folder = folder_with("confirm-yes", &target.ledger, &files);
    let command_line = tool().with_terminal(person(|asked| answers(asked, Ok("yes"))));

    let ran = run_apart(
        command_line,
        &typed_with_folder(&folder, "down", &["--to", "0"]),
    )
    .await;

    let shown = shown_plan(&target, &[(2, "second"), (1, "first")]);
    let out = format!("{shown}reverted 2 second\nreverted 1 first\nreverted 2 migrations\n");
    ran_as(&ran, ExitCode::SUCCESS, &out, "");
    assert!(!target.has_table(data, "first").await);
    assert!(!target.has_table(data, "second").await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn any_other_answer_ends_the_down_and_reverts_nothing() {
    let target = Target::new().await;
    let files = two_tables(&target);
    target.up(&files).await;
    let rows = target.rows().await;
    let folder = folder_with("confirm-other", &target.ledger, &files);
    let arguments = typed_with_folder(&folder, "down", &["2"]);
    let shown = shown_plan(&target, &[(2, "second"), (1, "first")]);
    let cases = [
        (
            person(|asked| answers(asked, Ok("y"))),
            "the answer `y` is not `yes`",
        ),
        (
            person(|asked| answers(asked, Err(io::Error::other("the input is gone")))),
            "the answer could not be read (the input is gone)",
        ),
    ];

    for (terminal, why) in cases {
        let ran = run_apart(tool().with_terminal(terminal), &arguments).await;

        let err = format!(
            "error (not-confirmed): {why}, so nothing was changed; to go on, run the command again and answer `yes`, or give `--yes` to go on with no question\n"
        );
        ran_as(&ran, ExitCode::FAILURE, &shown, &err);
        assert_eq!(target.rows().await, rows);
    }
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn without_a_terminal_and_without_yes_a_down_is_refused_and_asks_nothing() {
    let target = Target::new().await;
    let files = two_tables(&target);
    target.up(&files).await;
    let rows = target.rows().await;
    let folder = folder_with("confirm-no-terminal", &target.ledger, &files);

    let ran = run_apart(tool(), &typed_with_folder(&folder, "down", &["1"])).await;

    let err = "error (confirmation-needed): the command asks before it changes the target, and standard input is not a terminal, so no one can answer and nothing was changed; run the command from a terminal, or give `--yes` to go on with no question\n";
    ran_as(
        &ran,
        ExitCode::FAILURE,
        &shown_plan(&target, &[(2, "second")]),
        err,
    );
    assert_eq!(target.rows().await, rows);
}
