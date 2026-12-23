//! `unlock` against a real server: what it shows, when it clears the lock and when it does not.
//! One test needs no server: what is typed wrong.

use std::io;
use std::process::ExitCode;

use housemartin::__private::Terminal;
use housemartin::RunError;

use super::up::{ran_as, typed, typed_with_folder};
use super::{BUILD, folder_with, no_shown_question, program_of, run, run_apart, server_url, tool};
use crate::target::{LOCK_BY_HAND, StoredRow, Target, holder_by_hand};

/// What an `unlock` shows of the lock of [`Target::lock_by_hand`] before anyone agrees.
pub(super) fn shown_lock() -> String {
    let holder = holder_by_hand();
    format!(
        "server: {}\nlock: held by user `{}` since {} UTC, build `{}`, label `{}`\n\
         make sure that no run is alive: unlock cannot check it, and clearing the lock of a live \
         run can leave a ledger that every later run refuses\n",
        server_url(),
        holder.user,
        holder.since,
        holder.build,
        holder.label
    )
}

/// What an `unlock` shows when it cleared that lock.
pub(super) fn cleared() -> String {
    format!(
        "{}cleared the lock; the ledger holds a row `unlocked` for it\n",
        shown_lock()
    )
}

/// A terminal with a person at it, who answers a question that is shown with `ask`.
// SMELL: the tests of the question that `down` asks hold the same function. One terminal with a
// person at it, beside the helpers that every test of the command line shares, would do.
pub(super) fn person(ask: fn(&str) -> io::Result<String>) -> Terminal {
    Terminal {
        is_interactive: || true,
        ask,
        ask_hidden: |question| Err(io::Error::other(question.to_owned())),
    }
}

/// Gives `answer` when `asked` is the one question of an `unlock` of the lock of
/// [`Target::lock_by_hand`]. Any other question fails with its own text, so that a wrong one shows
/// in the failure of the test.
fn answers(asked: &str, answer: &str) -> io::Result<String> {
    let question = format!(
        "This will clear the lock held since {} UTC on the server at {}. Type yes to go on, or anything else to stop: ",
        holder_by_hand().since,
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
async fn an_unlock_of_a_target_with_no_lock_ends_with_not_locked_and_creates_nothing() {
    let target = Target::new().await;
    let program = program_of(target.source(&[]));
    let url = server_url();

    let ran = run_apart(program, &typed("unlock", &[])).await;

    let error = RunError::NotLocked {
        database: target.ledger.clone(),
    };
    let out = format!("server: {url}\n");
    let err = format!("error (not-locked): {error}\n");
    ran_as(&ran, ExitCode::FAILURE, &out, &err);
    assert!(!target.has_database(&target.ledger).await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn the_answer_yes_clears_the_lock_and_the_row_holds_what_it_said_and_the_label() {
    let target = Target::new().await;
    target.lock_by_hand(LOCK_BY_HAND).await;
    let folder = folder_with("unlock-yes", &target.ledger, &[]);
    let command_line = tool().with_terminal(person(|asked| answers(asked, "yes")));
    let arguments = typed_with_folder(&folder, "unlock", &["--label", " Night 4 "]);

    let ran = run_apart(command_line, &arguments).await;

    ran_as(&ran, ExitCode::SUCCESS, &cleared(), "");
    assert!(!target.has_lock().await);
    let written = target.written_by(BUILD, " Night 4 ").await;
    let expected = StoredRow {
        message: LOCK_BY_HAND.into(),
        ..written.row(1, "unlocked", 0, "")
    };
    assert_eq!(target.rows().await, [expected]);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn any_other_answer_leaves_the_lock_and_writes_no_row() {
    let target = Target::new().await;
    target.lock_by_hand(LOCK_BY_HAND).await;
    let command_line =
        program_of(target.source(&[])).with_terminal(person(|asked| answers(asked, "y")));

    let ran = run_apart(command_line, &typed("unlock", &[])).await;

    let since = holder_by_hand().since;
    let err = format!(
        "error (not-confirmed): the answer `y` is not `yes`, so nothing was changed; to go on, run the command again and answer `yes`, or give `--since \"{since}\"` to go on with no question\n"
    );
    ran_as(&ran, ExitCode::FAILURE, &shown_lock(), &err);
    assert_eq!(target.lock_comment().await, LOCK_BY_HAND);
    assert!(!target.has_table(&target.ledger, "ledger").await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn without_a_terminal_and_without_since_an_unlock_is_refused_and_the_lock_stays() {
    let target = Target::new().await;
    target.lock_by_hand(LOCK_BY_HAND).await;
    let program = program_of(target.source(&[]));

    let ran = run_apart(program, &typed("unlock", &[])).await;

    let since = holder_by_hand().since;
    let err = format!(
        "error (confirmation-needed): the command asks before it changes the target, and standard input is not a terminal, so no one can answer and nothing was changed; run the command from a terminal, or give `--since \"{since}\"` to go on with no question\n"
    );
    ran_as(&ran, ExitCode::FAILURE, &shown_lock(), &err);
    assert_eq!(target.lock_comment().await, LOCK_BY_HAND);
    assert!(!target.has_table(&target.ledger, "ledger").await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn since_with_the_time_of_the_lock_clears_it_and_asks_nothing() {
    let since = holder_by_hand().since;
    // The second form is the one in which every text shows the time.
    for named in [since.clone(), format!("{since} UTC")] {
        let target = Target::new().await;
        target.lock_by_hand(LOCK_BY_HAND).await;
        // A question would fail the test, because this person has no answer to give.
        let command_line = program_of(target.source(&[])).with_terminal(person(no_shown_question));

        let ran = run_apart(command_line, &typed("unlock", &["--since", &named])).await;

        ran_as(&ran, ExitCode::SUCCESS, &cleared(), "");
        assert!(!target.has_lock().await, "--since {named:?}");
        let written = target.written_by(BUILD, "").await;
        let expected = StoredRow {
            message: LOCK_BY_HAND.into(),
            ..written.row(1, "unlocked", 0, "")
        };
        assert_eq!(target.rows().await, [expected], "--since {named:?}");
    }
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn since_with_another_time_is_refused_with_both_times_and_the_lock_stays() {
    let target = Target::new().await;
    target.lock_by_hand(LOCK_BY_HAND).await;
    let program = program_of(target.source(&[]));
    let named = "2026-01-02 03:04:05.007";

    let ran = run_apart(program, &typed("unlock", &["--since", named])).await;

    let held = holder_by_hand().since;
    let err = format!(
        "error (since-differs): `--since` names the time `{named}`, and the lock on the target is held since `{held}`, so it is not the lock that was named, and nothing was changed; if the run of that lock is alive, wait for it, and if it is dead, make sure that no run is alive, then give `--since \"{held}\"`\n"
    );
    ran_as(&ran, ExitCode::FAILURE, &shown_lock(), &err);
    assert_eq!(target.lock_comment().await, LOCK_BY_HAND);
    assert!(!target.has_table(&target.ledger, "ledger").await);
}

#[test]
fn an_unlock_that_is_typed_wrong_is_wrong_usage() {
    let tool = tool();
    // Each case: what a person typed after `unlock`, and what only the message about that mistake
    // holds.
    let cases: [(&[&str], &str); 4] = [
        (&["--since"], "a value is required for '--since <TIME>'"),
        (&["--label"], "a value is required for '--label <TEXT>'"),
        (&["--yes"], "unexpected argument '--yes'"),
        (&["now"], "unexpected argument 'now'"),
    ];

    for (options, held) in cases {
        // A case that the parser lets through ends at the missing folder, before any request.
        let typed = [
            &[
                "--source",
                "no-such-folder",
                "unlock",
                "--url",
                "http://127.0.0.1:1/",
            ],
            options,
        ]
        .concat();

        let ran = run(&tool, &typed);

        assert_eq!(ran.status, ExitCode::from(2), "{options:?}: {}", ran.err);
        assert_eq!(ran.out, "", "{options:?}");
        assert!(
            ran.err.starts_with("error: ") && ran.err.contains(held),
            "{options:?}: {}",
            ran.err
        );
    }
}
