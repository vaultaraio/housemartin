//! `unlock` against a real server: what it shows, when it clears the lock and when it does not.
//! One test needs no server: what is typed wrong.

use std::io;
use std::process::ExitCode;

use housemartin::RunError;

use super::{
    BUILD, folder_with, no_shown_question, person, program_of, ran_as, run, run_apart, server_url,
    tool, typed, typed_with_folder,
};
use crate::stored_row::StoredRow;
use crate::target::{LOCK_BY_HAND, Target, holder_by_hand};

/// What an `unlock` shows of the lock of [`Target::lock_by_hand`] before anyone agrees.
pub(super) fn shown_lock() -> String {
    let holder = holder_by_hand();
    format!(
        "server: {}\nlock: held by user `{}` since {} UTC, build `{}`, label `{}`, lock ID `{}`\n\
         make sure that no run is alive and all requests have ended. Unlock cannot check this. \
         Clearing the lock of a live run stops that run, and a statement that it has sent goes on\n",
        server_url(),
        holder.user,
        holder.since,
        holder.build,
        holder.label,
        holder.id
    )
}

/// What an `unlock` shows when it cleared that lock.
pub(super) fn cleared() -> String {
    format!(
        "{}cleared the lock; the ledger holds a row `unlocked` for it\n",
        shown_lock()
    )
}

/// Gives `answer` when `asked` is the one question of an `unlock` of the lock of
/// [`Target::lock_by_hand`]. Any other question fails with its own text, so that a wrong one shows
/// in the failure of the test.
fn answers(asked: &str, answer: &str) -> io::Result<String> {
    let question = format!(
        "This will clear the lock {} held since {} UTC on the server at {}. Type yes to go on, or anything else to stop: ",
        holder_by_hand().id,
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

    let id = holder_by_hand().id;
    let err = format!(
        "error (not-confirmed): the answer `y` is not `yes`, so nothing was changed; to go on, run the command again and answer `yes`, or give `--lock-id {id}` to go on with no question\n"
    );
    ran_as(&ran, ExitCode::FAILURE, &shown_lock(), &err);
    assert_eq!(target.lock_comment().await, LOCK_BY_HAND);
    assert!(!target.has_table(&target.ledger, "ledger").await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn without_a_terminal_and_without_a_lock_id_an_unlock_is_refused_and_the_lock_stays() {
    let target = Target::new().await;
    target.lock_by_hand(LOCK_BY_HAND).await;
    let program = program_of(target.source(&[]));

    let ran = run_apart(program, &typed("unlock", &[])).await;

    let id = holder_by_hand().id;
    let err = format!(
        "error (confirmation-needed): the command asks before it changes the target, and standard input is not a terminal, so no one can answer and nothing was changed; run the command from a terminal, or give `--lock-id {id}` to go on with no question\n"
    );
    ran_as(&ran, ExitCode::FAILURE, &shown_lock(), &err);
    assert_eq!(target.lock_comment().await, LOCK_BY_HAND);
    assert!(!target.has_table(&target.ledger, "ledger").await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn the_lock_id_and_time_clear_it_and_ask_nothing() {
    let since = holder_by_hand().since;
    // The second form is the one in which every text shows the time.
    for named in [since.clone(), format!("{since} UTC")] {
        let target = Target::new().await;
        target.lock_by_hand(LOCK_BY_HAND).await;
        // A question would fail the test, because this person has no answer to give.
        let command_line = program_of(target.source(&[])).with_terminal(person(no_shown_question));

        let ran = run_apart(
            command_line,
            &typed(
                "unlock",
                &["--lock-id", &holder_by_hand().id, "--since", &named],
            ),
        )
        .await;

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

    let ran = run_apart(
        program,
        &typed(
            "unlock",
            &["--lock-id", &holder_by_hand().id, "--since", named],
        ),
    )
    .await;

    let held = holder_by_hand().since;
    let err = format!(
        "error (since-differs): `--since` names the time `{named}`, but this lock has been held since `{held}`. Nothing was changed. Check `status` and verify the lock ID and time\n"
    );
    ran_as(&ran, ExitCode::FAILURE, &shown_lock(), &err);
    assert_eq!(target.lock_comment().await, LOCK_BY_HAND);
    assert!(!target.has_table(&target.ledger, "ledger").await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn an_old_lock_id_cannot_clear_a_new_lock_at_the_same_time() {
    let target = Target::new().await;
    target.lock_by_hand(LOCK_BY_HAND).await;
    let old = target.lock_holder().await;
    let id: String = target.value("SELECT lower(hex(generateUUIDv4()))").await;
    let successor = LOCK_BY_HAND.replace(&old.id, &id);
    target.replace_lock(&successor).await;
    let unlock = |args: &[&str]| {
        let program = program_of(target.source(&[])).with_terminal(person(no_shown_question));
        let arguments = typed("unlock", args);
        async move { run_apart(program, &arguments).await }
    };

    let time_only = unlock(&["--since", &old.since]).await;
    assert_eq!(time_only.status, ExitCode::from(2));
    assert!(time_only.err.contains("--lock-id"));
    let stale = unlock(&["--lock-id", &old.id]).await;
    assert_eq!(stale.status, ExitCode::FAILURE);
    assert!(stale.err.contains("lock-differs"), "{}", stale.err);
    assert!(stale.err.contains("status"));
    assert!(!stale.err.contains("unlock --"));
    assert!(stale.out.contains(&id));
    assert_eq!(target.lock_comment().await, successor);
    assert!(!target.has_table(&target.ledger, "ledger").await);
    let matched = unlock(&["--lock-id", &id]).await;
    assert_eq!(matched.status, ExitCode::SUCCESS, "{}", matched.err);
    assert_eq!(target.rows().await[0].message, successor);

    target.lock_by_hand("unreadable").await;
    let status = run_apart(program_of(target.source(&[])), &typed("status", &[])).await;
    assert_eq!(status.status, ExitCode::SUCCESS);
    assert!(status.out.contains("Unidentified lock"));
    assert!(!status.out.contains("unlock --"));
    let legacy = unlock(&[]).await;
    assert_eq!(legacy.status, ExitCode::FAILURE);
    assert!(legacy.err.contains("lock-not-identified"));
    assert!(!legacy.err.contains("unlock --"));
    assert_eq!(target.lock_comment().await, "unreadable");
}

#[test]
fn an_unlock_that_is_typed_wrong_is_wrong_usage() {
    let tool = tool();
    // Each case: what a person typed after `unlock`, and what only the message about that mistake
    // holds.
    let cases: [(&[&str], &str); 5] = [
        (&["--lock-id"], "a value is required for '--lock-id <ID>'"),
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
