//! The question that a command asks before it changes a target, tried through `down`.

use std::io;
use std::process::ExitCode;

use super::down::shown_plan;
use crate::command_line::{
    BUILD, folder_with, person, ran_as, run, run_apart, server_url, tool, two_tables,
    typed_with_folder,
};
use crate::target::Target;

/// The one question of a `down` of both migrations.
fn question() -> String {
    format!(
        "This will revert 2 migrations on the server at {}. Type yes to go on, or anything else to stop: ",
        server_url()
    )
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
async fn a_changed_down_is_refused_after_yes() {
    use std::cell::Cell;
    use std::ffi::OsString;

    let target = Target::new().await;
    let client = target.client.clone().with_database(&target.data);
    let source = housemartin::source!("../../conformance/plan/up-some-applied/source");
    housemartin::runner!(client, source)
        .with_ledger_database(&target.ledger)
        .expect("the test's ledger name is valid")
        .up(housemartin::UpCommand::All)
        .await
        .expect("all three migrations apply");
    let mut expected = target.rows_without_times().await;
    let folder = folder_with("confirm-changed", &target.ledger, &[]);
    let first = typed_with_folder(&folder, "down", &["1", "--database", &target.data]);
    let label = "while waiting";
    let second = typed_with_folder(
        &folder,
        "down",
        &["2", "--yes", "--database", &target.data, "--label", label],
    );

    let ran = tokio::task::spawn_blocking(move || {
        // A terminal takes a function pointer. Keep the other command on the thread that asks.
        thread_local! {
            static SECOND: Cell<Vec<OsString>> = const { Cell::new(Vec::new()) };
        }
        SECOND.set(second);
        let terminal = person(|_| {
            let other = run(&tool(), &SECOND.take());
            assert_eq!(other.status, ExitCode::SUCCESS, "{}", other.err);
            Ok("yes".to_owned())
        });
        run(&tool().with_terminal(terminal), &first)
    })
    .await
    .expect("both commands run");

    let shown = format!(
        "server: {}\ndatabase: {}\nwould revert 3 add_venue\n  statement 1:\n    ALTER TABLE trades DROP COLUMN venue\nwould revert 1 migration\n",
        server_url(),
        target.data
    );
    assert!(
        target.has_table(&target.data, "trades").await,
        "{}",
        ran.out
    );
    assert_eq!(ran.out, shown);
    assert_eq!(ran.status, ExitCode::FAILURE);
    assert!(ran.err.starts_with("error (down-changed): "), "{}", ran.err);
    assert!(ran.err.contains("preview"), "{}", ran.err);
    let other = target.written_by(BUILD, label).await;
    let venue = |seq, kind| other.row(seq, kind, 3, "add_venue");
    let note = |seq, kind| other.row(seq, kind, 2, "add_note");
    expected.extend([
        venue(10, "started").statement("down", 1, "ALTER TABLE trades DROP COLUMN venue"),
        venue(11, "finished").statement("down", 1, ""),
        venue(12, "reverted"),
        note(13, "started").statement("down", 1, "ALTER TABLE trades DROP COLUMN note"),
        note(14, "finished").statement("down", 1, ""),
        note(15, "reverted"),
    ]);
    assert_eq!(target.rows_without_times().await, expected);
    assert!(!target.has_lock().await);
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
