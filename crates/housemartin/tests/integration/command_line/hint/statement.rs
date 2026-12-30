//! The hint for a statement that a person must resolve: its commands, that one of them works, and
//! which of the options that were typed a hint repeats.

use std::num::NonZeroU64;
use std::process::ExitCode;

use housemartin::__private::Terminal;
use housemartin::{
    DownCommand, LockHolder, PlanError, RequestError, RunError, Section, StatementWithNoOutcome,
    UpCommand,
};

use super::{as_written, resolve_hint, run_named, status_hint, url_option};
use crate::command_line::{
    BUILD, environment, folder_with, no_shown_question, program_of, ran_as, run_apart, server_url,
    tool,
};
use crate::target::{DatabaseUser, Target, revision_of};

/// The password of the database users of these tests, on a throwaway server.
const PASSWORD: &str = "a-hint-password";

/// One migration whose second statement passes the parse check and fails when it runs.
fn second_statement_fails(target: &Target) -> [(&'static str, String); 1] {
    let data = &target.data;
    let sql =
        format!("SELECT 1;\nINSERT INTO {data}.missing SELECT 1;\n-- housemartin:irreversible\n");
    [("0001_first.sql", sql)]
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_failed_statement_leads_to_status_whose_second_command_records_it_as_not_run() {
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
    let hint = status_hint("trades-admin", &url_option());
    let err = format!("error (statement-failed): {failed}\n{hint}");
    ran_as(&ran, ExitCode::FAILURE, "", &err);

    let refused = run_named(program_of(source.clone()), &up).await;

    let err = waiting_line() + &hint;
    ran_as(&refused, ExitCode::FAILURE, "", &err);

    // The command is taken from the output as a person would copy it.
    let status = run_named(
        program_of(source.clone()),
        &["/opt/app/bin/trades-admin", "status", "--url", &url],
    )
    .await;
    let commands = resolve_hint(
        "trades-admin",
        (1, "up", 2, &target.revision().await.to_string()),
        &url_option(),
    );
    assert!(
        status.out.contains(&super::indented(&commands, "     ")),
        "{}",
        status.out
    );
    let command = status
        .out
        .lines()
        .find(|line| line.ends_with("--not-run"))
        .map(str::trim)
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
async fn neither_a_file_nor_a_stored_down_that_fails_the_parse_check_needs_a_resolution() {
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

    let err = format!("error (statement-not-parsed): {error}\n");
    ran_as(&ran, ExitCode::FAILURE, "", &err);
    assert_eq!(target.rows().await.len(), 1);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_size_limit_on_a_stored_down_does_not_suggest_resolving_it() {
    let target = Target::new().await;
    let data = &target.data;
    let text = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../conformance/plan/up-some-applied/source/0001_create_trades.sql"
    ));
    let down = format!("DROP TABLE /*{}*/ trades", "0".repeat(4096));
    let source = target.source(&[(
        "0001_create_trades.sql",
        text.replace("DROP TABLE trades", &down),
    )]);
    housemartin::runner!(target.client.clone().with_database(data), source)
        .up(UpCommand::All)
        .await
        .expect("the server accepts the whole down");
    let rows = target.rows().await;
    assert_eq!(rows.len(), 3);
    let reader = DatabaseUser::new(&target).await;
    for database in [data, &target.ledger] {
        target
            .execute(&format!("GRANT SELECT ON {database}.* TO {}", reader.name))
            .await;
    }
    target
        .execute(&format!(
            "ALTER USER {} SETTINGS max_query_size = 1024",
            reader.name
        ))
        .await;
    let url = server_url();
    let mut arguments = vec!["down", "1", "--dry-run", "--url", &url, "--database", data];
    let preview = run_apart(program_of(target.source(&[])), &arguments).await;
    assert_eq!(preview.status, ExitCode::SUCCESS, "{}", preview.err);
    assert!(preview.out.contains(&down));

    arguments.extend(["--user", &reader.name]);
    let refused = run_apart(program_of(target.source(&[])), &arguments).await;
    assert_eq!(refused.status, ExitCode::FAILURE);
    assert_eq!(refused.out, "");
    for part in [
        "statement-not-parsed",
        "Code: 62.",
        "Max query size exceeded",
        "max_query_size",
    ] {
        assert!(refused.err.contains(part), "{}", refused.err);
    }
    for advice in [
        "resolve",
        "--ran",
        "by hand",
        "correct the statement in its file",
    ] {
        assert!(!refused.err.contains(advice), "{}", refused.err);
    }
    assert_eq!(target.rows().await, rows);
    assert!(target.has_table(data, "trades").await);
    assert!(!target.has_lock().await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn an_interrupted_down_preserves_both_resolution_choices() {
    let target = Target::new().await;
    let data = &target.data;
    target
        .up(&[
            (
                "0001_first.sql",
                format!("SELECT 1;\n-- housemartin:down\nSELECT 2; DROP TABLE {data}.missing;"),
            ),
            (
                "0002_second.sql",
                String::from("SELECT 1;\n-- housemartin:down\nSELECT 2;"),
            ),
        ])
        .await;
    let url = server_url();
    let arguments = ["down", "2", "--yes", "--url", &url];
    let failed = run_apart(program_of(target.source(&[])), &arguments).await;
    assert_eq!(failed.status, ExitCode::FAILURE);
    let hint = status_hint("housemartin", &url_option());
    let status = run_apart(program_of(target.source(&[])), &["status", "--url", &url]).await;
    assert!(status.out.contains(&super::indented(
        &resolve_hint(
            "housemartin",
            (1, "down", 2, &target.revision().await.to_string()),
            &url_option(),
        ),
        "     "
    )));
    for part in [
        "error (statement-failed)",
        "confirmed reverted versions [2] (1 of 2)",
        &format!("{}-12", target.ledger),
        "Code: 60.",
        "unknown",
        "no run",
        &hint,
    ] {
        assert!(failed.err.contains(part), "{}", failed.err);
    }
    assert!(!failed.err.contains("--dry-run"));
    assert_eq!(
        target.kinds().await.last().map(String::as_str),
        Some("unknown")
    );
}

/// A target on which the second statement of the first migration waits for a person, and a
/// database user with a password who may read its ledger.
async fn waiting_target_with_a_reader(target: &Target) -> DatabaseUser {
    let files = second_statement_fails(target);
    target
        .execute(&format!("CREATE DATABASE {}", target.ledger))
        .await;
    let client = target.client.clone().with_database(&target.ledger);
    let ran = housemartin::runner!(client, target.source(&files))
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
    let err = waiting_line() + &status_hint("housemartin", &options);
    ran_as(&ran, ExitCode::FAILURE, "", &err);

    let mut review = vec!["status"];
    review.extend_from_slice(&arguments[2..]);
    let status = run_apart(tool().with_terminal(person), &review).await;
    check_review(&target, &status, &options).await;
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
    let command_line = || program_of(source.clone()).with_environment(variables.clone());
    let ran = run_apart(command_line(), &["up", "--dry-run"]).await;

    let err = waiting_line() + &status_hint("housemartin", "");
    ran_as(&ran, ExitCode::FAILURE, "", &err);

    let status = run_apart(command_line(), &["status"]).await;
    check_review(&target, &status, "").await;
}

async fn check_review(target: &Target, status: &super::Ran, options: &str) {
    let client = target.client.clone().with_database(&target.ledger);
    let runner = housemartin::runner!(client, target.source(&[]));
    let revision = revision_of(&runner).await.to_string();
    let hint = resolve_hint("housemartin", (1, "up", 2, &revision), options);
    assert_eq!(status.status, ExitCode::SUCCESS, "{}", status.err);
    assert!(
        status.out.contains(&super::indented(&hint, "     ")),
        "{}",
        status.out
    );
    assert!(!status.out.contains(PASSWORD));
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_lost_lock_with_a_statement_leads_to_status_for_review() {
    let target = Target::new().await;
    let (ledger, data) = (&target.ledger, &target.data);
    // The statement moves the run's own lock away, and the comment moves with it (checked on
    // ClickHouse 27.1.1.785 on 24 December 2026).
    let moves = format!("RENAME TABLE {ledger}.lock TO {data}.lock_of_the_run");
    let source = target.source(&[(
        "0001_first.sql",
        format!("{moves};\n-- housemartin:irreversible\n"),
    )]);
    let url = server_url();

    let ran = run_apart(program_of(source), &["up", "--url", &url]).await;

    let comment: String = target
        .value(&format!(
            "SELECT comment FROM system.tables \
             WHERE database = '{data}' AND name = 'lock_of_the_run'"
        ))
        .await;
    let own: LockHolder =
        serde_json::from_str(&comment).expect("the comment of the run's lock is read");
    let lost = RunError::LockLost {
        database: ledger.clone(),
        holder: Box::new(own),
        found: None,
        statement: Some(Box::new(StatementWithNoOutcome {
            version: 1,
            name: "first".into(),
            section: Section::Up,
            position: 1,
            query_id: format!("{ledger}-1"),
            answer: None,
        })),
    };
    let hint = status_hint("housemartin", &url_option());
    let err = format!("error (lock-lost): {lost}\n{hint}");
    ran_as(&ran, ExitCode::FAILURE, "", &err);
}
