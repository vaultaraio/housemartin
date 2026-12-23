//! The hint after an error: the commands that it gives, how they are written and that they work.

use std::ffi::OsString;
use std::io;
use std::num::NonZeroU64;
use std::path::Path;
use std::process::ExitCode;
use std::sync::OnceLock;

use housemartin::__private::{CommandLine, Terminal};
use housemartin::{DownCommand, LockHolder, PlanError, RequestError, RunError, Section, UpCommand};

#[cfg(unix)]
use super::unlock::cleared;
use super::unlock::{person, shown_lock};
use super::up::ran_as;
use super::{
    BUILD, Ran, TestFolder, environment, folder_with, no_shown_question, program_of, run,
    run_apart, run_words, server_url, tool,
};
#[cfg(unix)]
use crate::target::StoredRow;
use crate::target::{DatabaseUser, LOCK_BY_HAND, Target, holder_by_hand};

/// The password of the database users of these tests, on a throwaway server.
const PASSWORD: &str = "a-hint-password";

/// A value as a hint writes it. A test folder can lie below a path that holds a space, so a test
/// does not assume that its path stays as it is.
pub(super) fn as_written(value: &str) -> String {
    let stays =
        |character: char| character.is_ascii_alphanumeric() || "_./:-@%+,=".contains(character);
    if !value.is_empty() && value.chars().all(stays) {
        value.to_owned()
    } else {
        format!("'{}'", value.replace('\'', r"'\''"))
    }
}

/// The hint that gives the two commands which resolve a statement. `options` is what a command
/// repeats of what was typed, each option after a space.
pub(super) fn resolve_hint(
    program: &str,
    (version, section, position): (u64, &str, u32),
    options: &str,
) -> String {
    let command = format!(
        "  {program} resolve --migration {version} --section {section} --statement {position}{options}"
    );
    format!(
        "hint: check on the target whether the statement ran, then record it with one of these commands:\n\
         {command} --ran\n\
         {command} --not-run\n"
    )
}

/// The hint for a statement of a stored down that the server cannot parse.
fn stored_down_hint(program: &str, version: u64, position: u32, options: &str) -> String {
    format!(
        "hint: a statement of a stored down cannot be corrected, so revert it by hand on the target, then record that it ran:\n\
         \x20 {program} resolve --migration {version} --section down --statement {position}{options} --ran\n"
    )
}

/// The hint that gives the command which clears the lock that was taken at `since`.
pub(super) fn unlock_hint(program: &str, since: &str, options: &str) -> String {
    format!(
        "hint: make sure first that no run is alive, then clear the lock:\n\
         \x20 {program} unlock --since {}{options}\n",
        as_written(since)
    )
}

/// A hint as the text of a status shows it, each line after `indent`.
pub(super) fn indented(hint: &str, indent: &str) -> String {
    hint.lines()
        .map(|line| format!("{indent}{line}\n"))
        .collect()
}

/// The option `--url` with the address of the server of the tests, as a command repeats it.
pub(super) fn url_option() -> String {
    format!(" --url {}", as_written(&server_url()))
}

/// What a command repeats when only the source folder and that address were typed.
pub(super) fn source_and_url(folder: &TestFolder) -> String {
    let source = as_written(&folder.path.to_string_lossy());
    format!(" --source {source}{}", url_option())
}

/// Runs a command line whose first word is the name that the program was started with.
async fn run_named(command_line: CommandLine, words: &[&str]) -> Ran {
    let words: Vec<OsString> = words.iter().map(OsString::from).collect();
    tokio::task::spawn_blocking(move || {
        run_words(&command_line, words.iter().map(OsString::as_os_str))
    })
    .await
    .unwrap_or_else(|error| panic!("the command line panicked: {error}"))
}

/// The hint that names the command which makes a missing source folder.
pub(super) fn new_hint(source: &str) -> String {
    format!(
        "hint: to make the folder and its first migration, run this command with a name of your own in place of `<name>`; to read another folder, give `--source <folder>`:\n\
         \x20 housemartin new \"<name>\"{source}\n"
    )
}

/// The `folder-not-read` line of the folder at `path`, as the library gives it.
fn folder_not_read(path: &Path) -> String {
    let Err(error) = housemartin::read_folder(path) else {
        panic!("the folder {} must not be there", path.display());
    };
    format!("error (folder-not-read): {error}\n")
}

#[test]
fn a_value_that_a_shell_would_split_or_change_is_quoted_in_a_hint() {
    // Each pair is a folder that is not there and the way a hint writes it.
    let cases = [
        ("no such folder", "'no such folder'"),
        ("it's not here", r"'it'\''s not here'"),
        ("$missing", "'$missing'"),
        ("missing_./:-@%+,=Az09", "missing_./:-@%+,=Az09"),
    ];

    for (folder, written) in cases {
        let ran = run(&tool(), &["check", "--source", folder]);

        let hint = new_hint(&format!(" --source {written}"));
        let err = folder_not_read(Path::new(folder)) + &hint;
        ran_as(&ran, ExitCode::FAILURE, "", &err);
    }

    // The folder is read before the address is looked at, so nothing is sent, and the hint of
    // `new` must not repeat an address that holds a password.
    let address = "http://someone:a-word@127.0.0.1:1/";
    let ran = run(
        &tool(),
        &["status", "--source", "no-folder", "--url", address],
    );

    let err = folder_not_read(Path::new("no-folder")) + &new_hint(" --source no-folder");
    ran_as(&ran, ExitCode::FAILURE, "", &err);
}

/// One migration whose second statement passes the parse check and fails when it runs.
fn second_statement_fails(target: &Target) -> [(&'static str, String); 1] {
    let data = &target.data;
    let sql =
        format!("SELECT 1;\nINSERT INTO {data}.missing SELECT 1;\n-- housemartin:irreversible\n");
    [("0001_first.sql", sql)]
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_failed_statement_gives_the_two_resolve_commands_and_the_second_one_resolves_it_as_not_run()
 {
    let target = Target::new().await;
    let files = second_statement_fails(&target);
    let source = target.source(&files);
    let url = server_url();
    let up = ["/opt/app/bin/trades-admin", "up", "--url", &url];

    let ran = run_named(program_of(source.clone()), &up).await;

    let rows = target.rows().await;
    assert_eq!(rows.len(), 4);
    let unknown = &rows[3];
    let failed = RunError::StatementFailed {
        version: 1,
        name: "first".into(),
        section: Section::Up,
        position: 2,
        query_id: format!("{}-3", target.ledger),
        answer: RequestError {
            error_code: unknown.error_code,
            message: unknown.message.clone(),
        },
    };
    let hint = resolve_hint("trades-admin", (1, "up", 2), &url_option());
    let err = format!("error (statement-failed): {failed}\n{hint}");
    ran_as(&ran, ExitCode::FAILURE, "", &err);

    let refused = run_named(program_of(source.clone()), &up).await;

    let err = waiting_line() + &hint;
    ran_as(&refused, ExitCode::FAILURE, "", &err);

    // The command is taken from the output as a person would copy it.
    let command = ran
        .err
        .lines()
        .last()
        .and_then(|line| line.strip_prefix("  "))
        .expect("the last line of the hint is a command");
    // It changes a target, so it must name the server of this test and no other.
    assert!(command.contains(&format!("{} ", url_option())), "{command}");
    let words: Vec<&str> = command.split(' ').collect();

    let resolved = run_named(program_of(source), &words).await;

    let out = format!(
        "server: {url}\n\
         recorded statement 2 of the up of migration 1 as not run\n\
         the next up sends the statement again\n"
    );
    ran_as(&resolved, ExitCode::SUCCESS, &out, "");
    let row = target
        .written_by(BUILD, "")
        .await
        .row(5, "resolved", 1, "first")
        .statement("up", 2, "");
    assert_eq!(target.rows().await[4..], [row]);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn only_a_stored_down_that_the_server_cannot_parse_gives_the_command_that_records_it_as_ran()
{
    let target = Target::new().await;
    let url = server_url();
    // The down of a file, which an up checks before anything is stored.
    let files = [(
        "0001_first.sql",
        String::from("SELECT 1;\n-- housemartin:down\nTHIS IS NOT SQL;\n"),
    )];
    let error = housemartin::runner!(target.client.clone(), target.source(&files))
        .dry_run_up(UpCommand::All)
        .await
        .expect_err("the server cannot parse the down of the file");

    let arguments = ["up", "--dry-run", "--url", &url];
    let ran = run_apart(program_of(target.source(&files)), &arguments).await;

    let err = format!("error (statement-not-parsed): {error}\n");
    ran_as(&ran, ExitCode::FAILURE, "", &err);

    // An up never stores a down that the server cannot parse, so the test writes the row itself.
    target.up(&[]).await;
    target
        .execute(&format!(
            "INSERT INTO {}.ledger (seq, kind, format, version, name, checksum, down, build, label) \
             VALUES (1, 'applied', 1, 1, 'first', '{}', ['SELECT 1', 'THIS IS NOT SQL'], \
             'written by hand', '')",
            target.ledger,
            "0".repeat(64)
        ))
        .await;
    let error = housemartin::runner!(target.client.clone(), target.source(&[]))
        .dry_run_down(DownCommand::Count(NonZeroU64::MIN))
        .await
        .expect_err("the server cannot parse the stored down");

    // With no `--yes` and no terminal, this command can change nothing.
    let arguments = ["down", "1", "--url", &url];
    let ran = run_apart(program_of(target.source(&[])), &arguments).await;

    let hint = stored_down_hint("housemartin", 1, 2, &url_option());
    let err = format!("error (statement-not-parsed): {error}\n{hint}");
    ran_as(&ran, ExitCode::FAILURE, "", &err);
    assert_eq!(target.rows().await.len(), 1);
}

/// A target on which the second statement of the first migration waits for a person, and a
/// database user with a password who may read its ledger.
async fn waiting_target_with_a_reader(target: &Target) -> DatabaseUser {
    let files = second_statement_fails(target);
    let ran = housemartin::runner!(target.client.clone(), target.source(&files))
        .up(UpCommand::All)
        .await;
    assert!(
        ran.is_err(),
        "the second statement names a table that does not exist"
    );
    let user = DatabaseUser::with_password(target, PASSWORD).await;
    target
        .execute(&format!(
            "GRANT SELECT ON {}.* TO {}",
            target.ledger, user.name
        ))
        .await;
    user
}

/// The error line of an `up` while the statement of [`second_statement_fails`] waits for a person.
fn waiting_line() -> String {
    let waiting = PlanError::StatementWaitingForAPerson {
        version: 1,
        section: Section::Up,
        position: 2,
    };
    format!("error (statement-waiting-for-a-person): {waiting}\n")
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_hint_repeats_the_options_that_were_typed_and_quotes_them() {
    let target = Target::new().await;
    let ledger = &target.ledger;
    let user = waiting_target_with_a_reader(&target).await;
    // The name of the folder holds a space, and the address holds a `?`.
    let folder = folder_with(
        "hint typed options",
        ledger,
        &second_statement_fails(&target),
    );
    let source = folder.path.to_string_lossy();
    let url = format!("{}?database={ledger}", server_url());
    let person = Terminal {
        is_interactive: || true,
        ask: no_shown_question,
        ask_hidden: |_| Ok(PASSWORD.to_owned()),
    };
    // The options are typed in another order than the one a hint writes them in.
    let arguments = [
        "up",
        "--dry-run",
        "--ask-password",
        "--database",
        ledger,
        "--user",
        &user.name,
        "--url",
        &url,
        "--source",
        &source,
    ];

    let ran = run_apart(tool().with_terminal(person), &arguments).await;

    let options = format!(
        " --source {} --url '{url}' --user {} --database {ledger} --ask-password",
        as_written(&source),
        user.name
    );
    let err = waiting_line() + &resolve_hint("housemartin", (1, "up", 2), &options);
    ran_as(&ran, ExitCode::FAILURE, "", &err);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_hint_repeats_nothing_that_came_from_a_variable() {
    let target = Target::new().await;
    let user = waiting_target_with_a_reader(&target).await;
    let url = server_url();
    let variables = environment(&[
        ("HOUSEMARTIN_URL", &url),
        ("HOUSEMARTIN_USER", &user.name),
        ("HOUSEMARTIN_DATABASE", &target.ledger),
        ("HOUSEMARTIN_PASSWORD", PASSWORD),
    ]);
    let source = target.source(&second_statement_fails(&target));
    let command_line = program_of(source).with_environment(variables);

    // The one command of these tests with no `--url`: the variables name the server, and a dry
    // run only reads.
    let ran = run_apart(command_line, &["up", "--dry-run"]).await;

    let err = waiting_line() + &resolve_hint("housemartin", (1, "up", 2), "");
    ran_as(&ran, ExitCode::FAILURE, "", &err);
}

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
