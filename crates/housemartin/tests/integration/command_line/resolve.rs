//! `resolve` on the command line: what it records, what it prints and what it refuses.

use std::ffi::OsString;
use std::num::NonZeroU64;
use std::process::ExitCode;

use housemartin::{DownCommand, ResolveError, RunError, Runner, Section, UpCommand};

use super::hint::{status_hint, unlock_hint, url_option};
use super::{
    BUILD, create_table, folder_with, program, program_of, run, run_apart, server_url, tool,
};
use crate::stored_row::StoredRow;
use crate::target::{LOCK_BY_HAND, Target, holder_by_hand};

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_failed_statement_is_resolved_as_not_run_with_the_label_of_the_run() {
    let target = Target::new().await;
    let data = &target.data;
    let files = [(
        "0001_first.sql",
        format!(
            "CREATE TABLE {data}.t (id UInt64) ENGINE = MergeTree ORDER BY id;\n\
             INSERT INTO {data}.missing SELECT 1;\n\
             -- housemartin:irreversible\n"
        ),
    )];
    housemartin::runner!(target.client.clone(), target.source(&files))
        .up(UpCommand::All)
        .await
        .expect_err("the second statement names a table that does not exist");
    let folder = folder_with("resolve-not-run", &target.ledger, &files);
    let revision = target.revision().await.to_string();
    let url = server_url();
    let mut typed = vec!["--source".into(), folder.path.clone().into_os_string()];
    typed.extend(
        [
            "resolve",
            "--at",
            &revision,
            "--url",
            &url,
            "--migration",
            "1",
            "--section",
            "up",
            "--statement",
            "2",
            "--not-run",
            "--label",
            "checked on the target",
        ]
        .map(OsString::from),
    );

    let ran = run_apart(tool(), &typed).await;

    assert_eq!(ran.err, "");
    assert_eq!(ran.status, ExitCode::SUCCESS);
    assert_eq!(
        ran.out,
        format!(
            "server: {url}\n\
             recorded statement 2 of the up of migration 1 as not run\n\
             the next up sends the statement again\n"
        )
    );
    let resolved = target
        .written_by(BUILD, "checked on the target")
        .await
        .row(5, "resolved", 1, "first")
        .statement("up", 2, "");
    assert_eq!(target.rows().await[4..], [resolved]);
    assert!(!target.has_lock().await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_program_with_a_built_in_source_resolves_a_statement_of_a_down_as_ran() {
    let mut target = Target::new().await;
    target.client = target.client.clone().with_database(&target.data);
    let data = &target.data;
    let files = [(
        "0001_first.sql",
        format!(
            "CREATE TABLE {data}.t (id UInt64) ENGINE = MergeTree ORDER BY id;\n\
             -- housemartin:down\n\
             DROP TABLE {data}.t;\n\
             INSERT INTO {data}.missing SELECT 1;\n"
        ),
    )];
    target.up(&files).await;
    Runner::new(target.client.clone(), target.source(&files), "a test")
        .down(DownCommand::Count(NonZeroU64::MIN))
        .await
        .expect_err("the second statement of the down names a table that does not exist");
    let revision = target.revision().await.to_string();
    let url = server_url();
    let typed = [
        "resolve",
        "--at",
        &revision,
        "--url",
        &url,
        "--database",
        data,
        "--migration",
        "1",
        "--section",
        "down",
        "--statement",
        "2",
        "--ran",
    ];

    let ran = run_apart(program_of(target.source(&files)), &typed).await;

    assert_eq!(ran.err, "");
    assert_eq!(ran.status, ExitCode::SUCCESS);
    assert_eq!(
        ran.out,
        format!(
            "server: {url}\n\
             database: {data}\n\
             recorded statement 2 of the down of migration 1 as ran\n\
             the next down leaves the statement out\n"
        )
    );
    let resolved = target
        .written_by(BUILD, "")
        .await
        .row(8, "resolved", 1, "first")
        .statement("down", 2, "");
    assert_eq!(
        target.rows().await[7..],
        [StoredRow {
            ran: true,
            ..resolved
        }]
    );
    assert!(!target.has_lock().await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_statement_that_the_ledger_does_not_hold_is_refused_and_no_row_is_written() {
    let target = Target::new().await;
    target.up(&[]).await;
    let revision = target.revision().await.to_string();
    let url = server_url();
    let typed = [
        "resolve",
        "--at",
        &revision,
        "--url",
        &url,
        "--migration",
        "1",
        "--section",
        "up",
        "--statement",
        "1",
        "--ran",
    ];

    let ran = run_apart(program_of(target.source(&[])), &typed).await;

    let refusal = ResolveError::StatementNotResolvable {
        version: 1,
        section: Section::Up,
        position: 1,
    };
    assert_eq!(
        ran.err,
        format!("error (statement-not-resolvable): {refusal}\n")
    );
    assert_eq!(ran.status, ExitCode::FAILURE);
    assert_eq!(ran.out, "");
    assert!(target.rows().await.is_empty());
    assert!(!target.has_lock().await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_resolve_on_a_locked_target_is_refused_and_no_row_is_written() {
    let target = Target::new().await;
    target.up(&[]).await;
    // The lock of another run.
    target.lock_by_hand(LOCK_BY_HAND).await;
    let revision = target.revision().await.to_string();
    let url = server_url();
    let typed = [
        "resolve",
        "--at",
        &revision,
        "--url",
        &url,
        "--migration",
        "1",
        "--section",
        "up",
        "--statement",
        "1",
        "--ran",
    ];

    let ran = run_apart(program_of(target.source(&[])), &typed).await;

    let locked = RunError::Locked {
        guarded: false,
        database: target.ledger.clone(),
        holder: Box::new(holder_by_hand()),
    };
    let hint = unlock_hint("housemartin", &holder_by_hand().since, &url_option());
    assert_eq!(ran.err, format!("error (locked): {locked}\n{hint}"));
    assert_eq!(ran.status, ExitCode::FAILURE);
    assert_eq!(ran.out, "");
    assert!(target.rows().await.is_empty());
    assert_eq!(target.lock_comment().await, LOCK_BY_HAND);

    target
        .execute(&format!("DROP TABLE {}.ledger", target.ledger))
        .await;
    let missing = run_apart(program_of(target.source(&[])), &typed).await;
    assert_eq!(missing.status, ExitCode::FAILURE);
    assert!(missing.err.contains("ledger-changed"));
    assert!(
        missing
            .err
            .ends_with(&status_hint("housemartin", &url_option()))
    );
    assert!(!target.has_table(&target.ledger, "ledger").await);
    assert_eq!(target.lock_comment().await, LOCK_BY_HAND);
}

#[test]
fn a_resolve_that_is_typed_wrong_is_wrong_usage() {
    let tool = tool();
    let program = program();
    // Each case: the program, what a person typed after the address and what only the message
    // about that mistake holds.
    let cases = [
        (
            &program,
            "--migration 3 --section up --statement 2",
            "\n  <--ran|--not-run>\n",
        ),
        (
            &tool,
            "--migration 3 --section up --statement 2",
            "\n  <--ran|--not-run>\n",
        ),
        (
            &program,
            "--migration 3 --section up --statement 2 --ran --not-run",
            "'--ran' cannot be used with '--not-run'",
        ),
        (
            &program,
            "--section up --statement 2 --ran",
            "\n  --migration <VERSION>\n",
        ),
        (
            &program,
            "--migration 3 --statement 2 --ran",
            "\n  --section <SECTION>\n",
        ),
        (
            &program,
            "--migration 3 --section up --ran",
            "\n  --statement <POSITION>\n",
        ),
        (
            &program,
            "--migration 3 --section sideways --statement 2 --ran",
            "'sideways' for '--section <SECTION>'",
        ),
        (
            &program,
            "--migration 0 --section up --statement 2 --ran",
            "'0' for '--migration <VERSION>'",
        ),
        (
            &program,
            "--migration 1.5 --section up --statement 2 --ran",
            "'1.5' for '--migration <VERSION>'",
        ),
        (
            &program,
            "--migration 3 --section up --statement 0 --ran",
            "'0' for '--statement <POSITION>'",
        ),
        (
            &program,
            "--migration 3 --section up --statement x --ran",
            "'x' for '--statement <POSITION>'",
        ),
        (
            &program,
            "--version 3 --section up --statement 2 --ran",
            "unexpected argument '--version'",
        ),
    ];

    let valid = "12345678-1234-1234-1234-123456789abc:2";
    let correct = "--migration 1 --section up --statement 1 --ran";
    for at in [
        "",
        "bad",
        "12345678:1234-1234-1234-123456789abc:1",
        "1234567z-1234-1234-1234-123456789abc:1",
        "12345678-1234-1234-1234-123456789abc:",
        "12345678_1234-1234-1234-123456789abc:1",
        "00000000-0000-0000-0000-000000000000:1",
        "12345678-1234-1234-1234-123456789abc:x",
        "12345678123412341234123456789abc:1",
        "12345678-1234-1234-1234-123456789abc:+1",
    ] {
        let mut args = vec!["resolve", "--url", "http://127.0.0.1:1/"];
        args.extend(correct.split_whitespace());
        if !at.is_empty() {
            args.extend(["--at", at]);
        }
        let ran = run(&program, &args);
        assert_eq!(ran.status, ExitCode::from(2));
        assert!(ran.err.contains("--at"), "{}", ran.err);
    }
    for (command_line, typed, named) in cases {
        // Nothing listens at this address, so a case that the parser lets through fails here.
        let address = ["resolve", "--at", valid, "--url", "http://127.0.0.1:1/"];
        let arguments: Vec<&str> = address.into_iter().chain(typed.split(' ')).collect();
        let ran = run(command_line, &arguments);

        assert_eq!(ran.status, ExitCode::from(2), "{typed:?}");
        assert_eq!(ran.out, "", "{typed:?}");
        assert!(
            ran.err.starts_with("error: ") && ran.err.contains(named),
            "{typed:?}: {}",
            ran.err
        );
    }
}

async fn review_commands(target: &Target, output: &str) -> [String; 2] {
    let ledger = &target.ledger;
    let uuid = target
        .value::<String>(&format!(
            "SELECT toString(uuid) FROM system.tables \
             WHERE database = '{ledger}' AND name = 'ledger' LIMIT 1 \
             SETTINGS max_rows_to_read = 1000000, max_execution_time = 30"
        ))
        .await;
    let last = target
        .rows()
        .await
        .last()
        .unwrap_or_else(|| panic!("the ledger should hold an attempted statement"))
        .seq;
    let copied = output
        .lines()
        .filter_map(|line| line.trim().strip_prefix("housemartin resolve "))
        .map(|options| format!("resolve {options}"))
        .collect::<Vec<_>>();
    let expected = format!(
        "resolve --migration 1 --section up --statement 1 --at {uuid}:{last}{}",
        url_option()
    );
    assert_eq!(
        copied,
        [format!("{expected} --ran"), format!("{expected} --not-run")]
    );
    copied
        .try_into()
        .unwrap_or_else(|_| panic!("expected both commands"))
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_copied_resolution_cannot_retry_a_later_insert() {
    let target = Target::new().await;
    let data = &target.data;
    let ledger = &target.ledger;
    let files = [(
        "0001_first.sql",
        format!("INSERT INTO {data}.trades SELECT 1;\n-- housemartin:irreversible\n"),
    )];
    let url = server_url();
    let run = async |args: &[&str]| run_apart(program_of(target.source(&files)), args).await;
    let up = ["up", "--url", &url];
    let review = async || {
        let status = run(&["status", "--url", &url]).await;
        assert_eq!(status.status, ExitCode::SUCCESS, "{}", status.err);
        review_commands(&target, &status.out).await
    };
    let hint = status_hint("housemartin", &url_option());
    let failed = run(&up).await;
    assert_eq!(failed.status, ExitCode::FAILURE);
    assert!(failed.err.contains("statement-failed") && failed.err.ends_with(&hint));
    assert!(!failed.err.contains(" resolve --"));
    assert_eq!(target.kinds().await, ["started", "unknown"]);
    assert!(!target.has_table(data, "trades").await);
    let [_, first] = review().await;
    let copied = first.split_whitespace().collect::<Vec<_>>();
    assert_eq!(run(&copied).await.status, ExitCode::SUCCESS);

    let refuse = async || {
        let before = target.rows().await;
        let stale = run(&copied).await;
        assert_eq!(stale.status, ExitCode::FAILURE);
        assert!(
            stale.err.contains("ledger-changed") && stale.err.ends_with(&hint),
            "{}",
            stale.err
        );
        assert_eq!(target.rows().await, before);
        assert!(!target.has_lock().await);
    };
    refuse().await;
    target.execute(&create_table(&target, "trades")).await;
    target
        .execute(&format!(
            "ALTER TABLE {ledger}.ledger ADD CONSTRAINT interrupted CHECK seq != 5"
        ))
        .await;
    let retry = run(&up).await;
    assert!(
        retry.err.contains("outcome-not-written") && retry.err.ends_with(&hint),
        "{}",
        retry.err
    );
    assert_eq!(retry.status, ExitCode::FAILURE);
    assert!(!retry.err.contains(" resolve --"));
    target
        .execute(&format!(
            "ALTER TABLE {ledger}.ledger DROP CONSTRAINT interrupted"
        ))
        .await;
    assert_eq!(
        target.kinds().await,
        ["started", "unknown", "resolved", "started"]
    );
    refuse().await;
    let [ran, second] = review().await;
    assert_ne!(first, second);
    assert_eq!(
        run(&ran.split_whitespace().collect::<Vec<_>>())
            .await
            .status,
        ExitCode::SUCCESS
    );
    let confirmed = run(&["status", "--url", &url]).await;
    assert_eq!(confirmed.status, ExitCode::SUCCESS, "{}", confirmed.err);
    assert!(!confirmed.out.contains(" resolve --"));
    assert_eq!(run(&up).await.status, ExitCode::SUCCESS);
    assert_eq!(
        target.kinds().await,
        [
            "started", "unknown", "resolved", "started", "resolved", "applied"
        ]
    );
    assert!(target.rows().await[4].ran);
    assert_eq!(
        target
            .value::<u64>(&format!("SELECT count() FROM {data}.trades LIMIT 1"))
            .await,
        1
    );
}
