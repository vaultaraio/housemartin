//! `adopt` against a real server: what it shows, what it asks and what it records.

use std::io;
use std::process::ExitCode;

use crate::command_line::{
    BUILD, folder_with, person, program_of, ran_as, run_apart, server_url, tool, two_tables, typed,
    typed_with_folder,
};
use crate::target::Target;

/// The list that an adopt of the migrations of `two_tables` shows before it says what follows.
fn listed() -> String {
    format!(
        "server: {}\nwould adopt 1 first\nwould adopt 2 second\nwould adopt 2 migrations",
        server_url()
    )
}

/// What an adopt that goes on to its question shows: [`listed`] and what the adopt takes on trust.
fn shown() -> String {
    format!(
        "{}\nan adopt records each migration above as applied and runs none of them; nothing checks that the target already holds their result\n",
        listed()
    )
}

/// What an adopt that records both migrations prints in all.
fn adopted() -> String {
    format!(
        "{}adopted 1 first\nadopted 2 second\nadopted 2 migrations\n",
        shown()
    )
}

/// Gives `answer` to the one question of an adopt of both migrations. Any other question fails with
/// its own text, so that a wrong one shows in the failure of the test.
fn answers(asked: &str, answer: &str) -> io::Result<String> {
    let question = format!(
        "This will adopt 2 migrations on the server at {}. Type yes to go on, or anything else to stop: ",
        server_url()
    );
    if asked == question {
        Ok(answer.to_owned())
    } else {
        Err(io::Error::other(asked.to_owned()))
    }
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn the_answer_yes_lets_an_adopt_record_the_migrations_that_it_listed() {
    let target = Target::new().await;
    let folder = folder_with("adopt-yes", &target.ledger, &two_tables(&target));
    let command_line = tool().with_terminal(person(|asked| answers(asked, "yes")));

    let arguments = typed_with_folder(&folder, "adopt", &["--to", "2"]);
    let ran = run_apart(command_line, &arguments).await;

    ran_as(&ran, ExitCode::SUCCESS, &adopted(), "");
    assert_eq!(target.kinds().await, ["adopted", "adopted"]);
    assert!(!target.has_table(&target.data, "first").await);
    assert!(!target.has_table(&target.data, "second").await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn any_other_answer_ends_the_adopt_and_records_nothing() {
    let target = Target::new().await;
    let folder = folder_with("adopt-no", &target.ledger, &two_tables(&target));
    let command_line = tool().with_terminal(person(|asked| answers(asked, "no")));

    let arguments = typed_with_folder(&folder, "adopt", &["--to", "2"]);
    let ran = run_apart(command_line, &arguments).await;

    let err = "error (not-confirmed): the answer `no` is not `yes`, so nothing was changed; to go on, run the command again and answer `yes`, or give `--yes` to go on with no question\n";
    ran_as(&ran, ExitCode::FAILURE, &shown(), err);
    assert!(!target.has_database(&target.ledger).await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn adopt_with_yes_asks_nothing_and_records_its_label() {
    let target = Target::new().await;
    let folder = folder_with("adopt-label", &target.ledger, &two_tables(&target));

    let options = ["--to", "2", "--yes", "--label", " Moved in "];
    let ran = run_apart(tool(), &typed_with_folder(&folder, "adopt", &options)).await;

    ran_as(&ran, ExitCode::SUCCESS, &adopted(), "");
    let rows = target.rows().await;
    let written: Vec<(&str, &str, &str)> = rows
        .iter()
        .map(|row| (row.kind.as_str(), row.build.as_str(), row.label.as_str()))
        .collect();
    assert_eq!(written, [("adopted", BUILD, " Moved in "); 2]);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_dry_run_of_an_adopt_prints_the_list_and_changes_nothing() {
    let target = Target::new().await;
    let program = program_of(target.source(&two_tables(&target)));

    let ran = run_apart(program, &typed("adopt", &["--to", "2", "--dry-run"])).await;

    let out = format!("{}; nothing was changed\n", listed());
    ran_as(&ran, ExitCode::SUCCESS, &out, "");
    assert!(!target.has_database(&target.ledger).await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn an_adopt_with_nothing_to_record_says_so_and_asks_nothing() {
    let target = Target::new().await;
    let files = two_tables(&target);
    target.up(&files).await;
    let rows = target.rows().await;
    let folder = folder_with("adopt-nothing", &target.ledger, &files);

    let ran = run_apart(tool(), &typed_with_folder(&folder, "adopt", &["--to", "2"])).await;

    let out = format!(
        "server: {}\nnothing to adopt; nothing was changed\n",
        server_url()
    );
    ran_as(&ran, ExitCode::SUCCESS, &out, "");
    assert_eq!(target.rows().await, rows);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn without_a_terminal_and_without_yes_an_adopt_is_refused_and_asks_nothing() {
    let target = Target::new().await;
    let folder = folder_with("adopt-no-terminal", &target.ledger, &two_tables(&target));

    let ran = run_apart(tool(), &typed_with_folder(&folder, "adopt", &["--to", "2"])).await;

    let err = "error (confirmation-needed): the command asks before it changes the target, and standard input is not a terminal, so no one can answer and nothing was changed; run the command from a terminal, or give `--yes` to go on with no question\n";
    ran_as(&ran, ExitCode::FAILURE, &shown(), err);
    assert!(!target.has_database(&target.ledger).await);
}
