//! The hint for a lock that is held: its command works as a shell reads it, and an `unlock` that
//! finds another lock gives the command for that one. A run that lost its own lock gives none.

use std::io;
use std::process::ExitCode;
use std::sync::OnceLock;

use housemartin::{LockHolder, RunError};

#[cfg(unix)]
use super::run_named;
use super::{unlock_hint, url_option};
#[cfg(unix)]
use crate::command_line::BUILD;
#[cfg(unix)]
use crate::command_line::unlock::cleared;
use crate::command_line::unlock::shown_lock;
use crate::command_line::{create_table, person, program_of, ran_as, run_apart, server_url};
#[cfg(unix)]
use crate::target::StoredRow;
use crate::target::{LOCK_BY_HAND, Target, holder_by_hand};

/// The words that a POSIX shell reads in `line`. The shell only prints them and runs no command of
/// the line.
#[cfg(unix)]
fn shell_words(line: &str) -> Vec<String> {
    let script = format!("set -- {line}; printf '%s\\n' \"$@\"");
    let output = std::process::Command::new("sh")
        .args(["-c", &script])
        .output()
        .unwrap_or_else(|error| panic!("the test cannot run sh: {error}"));
    assert!(output.status.success(), "sh cannot read: {line}");
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::to_owned)
        .collect()
}

#[cfg(unix)]
#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn the_unlock_command_of_a_hint_as_a_shell_reads_it_clears_the_lock() {
    let target = Target::new().await;
    target.lock_by_hand(LOCK_BY_HAND).await;
    let source = target.source(&[]);
    let url = server_url();

    let refused = run_apart(program_of(source.clone()), &["up", "--url", &url]).await;

    let locked = RunError::Locked {
        database: target.ledger.clone(),
        holder: Box::new(holder_by_hand()),
    };
    let since = holder_by_hand().since;
    let hint = unlock_hint("housemartin", &since, &url_option());
    let err = format!("error (locked): {locked}\n{hint}");
    ran_as(&refused, ExitCode::FAILURE, "", &err);

    let command = refused
        .err
        .lines()
        .last()
        .and_then(|line| line.strip_prefix("  "))
        .expect("the last line of the hint is a command");
    let words = shell_words(command);
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    // It changes a target, so it must name the server of this test and no other.
    assert!(
        words.windows(2).any(|pair| pair == ["--url", &url]),
        "{words:?}"
    );
    // The time holds a space, and the shell gives it back as one word with no quote.
    assert!(
        words.windows(2).any(|pair| pair == ["--since", &since]),
        "{words:?}"
    );

    let unlocked = run_named(program_of(source), &words).await;

    ran_as(&unlocked, ExitCode::SUCCESS, &cleared(), "");
    assert!(!target.has_lock().await);
    let written = target.written_by(BUILD, "").await;
    let expected = StoredRow {
        message: LOCK_BY_HAND.into(),
        ..written.row(1, "unlocked", 0, "")
    };
    assert_eq!(target.rows().await, [expected]);
}

/// The ledger database whose lock [`another_run_takes_the_lock`] changes. A question is a plain
/// function, so the name reaches it through here.
static LEDGER_OF_A_TAKEN_LOCK: OnceLock<String> = OnceLock::new();

/// The time of the lock that another run takes while a person reads the question of an `unlock`.
const LATER: &str = "2026-01-02 03:04:05.007";

/// Answers `yes`, after another run has taken the lock that the person was shown.
fn another_run_takes_the_lock(_question: &str) -> io::Result<String> {
    let ledger = LEDGER_OF_A_TAKEN_LOCK
        .get()
        .ok_or_else(|| io::Error::other("the test has named no ledger"))?;
    let comment = LOCK_BY_HAND.replace(&holder_by_hand().since, LATER);
    let sql = format!("ALTER TABLE {ledger}.lock MODIFY COMMENT '{comment}'");
    let client = crate::server::client();
    tokio::runtime::Handle::current()
        .block_on(client.query_raw(&sql).execute())
        .map_err(io::Error::other)?;
    Ok("yes".to_owned())
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn an_unlock_that_finds_another_lock_gives_the_command_for_that_one_with_its_options() {
    let target = Target::new().await;
    target.lock_by_hand(LOCK_BY_HAND).await;
    LEDGER_OF_A_TAKEN_LOCK
        .set(target.ledger.clone())
        .expect("one test names the ledger");
    let command_line =
        program_of(target.source(&[])).with_terminal(person(another_run_takes_the_lock));
    let url = server_url();

    let ran = run_apart(command_line, &["unlock", "--url", &url]).await;

    let differs = RunError::LockDiffers {
        database: target.ledger.clone(),
        holder: Box::new(LockHolder {
            since: LATER.into(),
            ..holder_by_hand()
        }),
    };
    let hint = unlock_hint("housemartin", LATER, &url_option());
    let err = format!("error (lock-differs): {differs}\n{hint}");
    ran_as(&ran, ExitCode::FAILURE, &shown_lock(), &err);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_lost_lock_with_no_statement_gives_no_hint() {
    let target = Target::new().await;
    let source = target.source(&[(
        "0001_first.sql",
        format!(
            "{};\n-- housemartin:irreversible\n",
            create_table(&target, "t")
        ),
    )]);
    let url = server_url();
    target.up(&[]).await;
    // The server will take 2 s to write the last row of the run, and the run checks the lock before
    // it sends that row. So the test can replace the lock while the row is written, and the run
    // finds out at the release.
    target.slow_rows_of_kind("applied").await;

    let running =
        tokio::spawn(async move { run_apart(program_of(source), &["up", "--url", &url]).await });
    target.wait_for_row(&running, "applied").await;
    let own: LockHolder = serde_json::from_str(&target.lock_comment().await)
        .expect("the comment of the run's lock is read");
    target.replace_lock(LOCK_BY_HAND).await;
    let ran = running.await.expect("the command line does not panic");

    let lost = RunError::LockLost {
        database: target.ledger.clone(),
        holder: Box::new(own),
        found: Some(Box::new(holder_by_hand())),
        statement: None,
    };
    let err = format!("error (lock-lost): {lost}\n");
    ran_as(&ran, ExitCode::FAILURE, "", &err);
}
