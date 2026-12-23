//! `up` against a real server: what it prints and what it leaves on the target. One test needs no
//! server: `up` and `down` refuse an address before any request. The helpers that the tests of
//! `down` and of the question use too are here.

use std::ffi::OsString;
use std::process::ExitCode;

use housemartin::{Migration, RequestError, RunError, Section, UpCommand};

use super::hint::{resolve_hint, source_and_url};
use super::{
    BUILD, Ran, TestFolder, folder_with, program, program_of, run, run_apart, server_url, tool,
};
use crate::target::{StoredRow, Target};

/// What a person types to run `command` with these options on the server of the tests.
// SMELL: the helpers of this file serve the tests of `down` and of the question too, and
// `typed_with_folder` repeats what `status_of_folder` builds for `status`. Their home is beside the
// helpers that every test of the command line shares, with one helper for any command.
pub(super) fn typed(command: &str, options: &[&str]) -> Vec<OsString> {
    let url = server_url();
    [command, "--url", &url]
        .iter()
        .chain(options)
        .map(OsString::from)
        .collect()
}

/// [`typed`] for the standalone tool, with the source of `folder`.
pub(super) fn typed_with_folder(
    folder: &TestFolder,
    command: &str,
    options: &[&str],
) -> Vec<OsString> {
    let mut arguments = vec![
        OsString::from("--source"),
        folder.path.clone().into_os_string(),
    ];
    arguments.extend(typed(command, options));
    arguments
}

/// The statement that creates the table of this name in the data database.
pub(super) fn create_table(target: &Target, table: &str) -> String {
    format!(
        "CREATE TABLE {}.{table} (id UInt64) ENGINE = MergeTree ORDER BY id",
        target.data
    )
}

/// A migration that creates the table of this name and drops it in its down.
pub(super) fn table_with_a_down(target: &Target, table: &str) -> String {
    format!(
        "{};\n-- housemartin:down\nDROP TABLE {}.{table};\n",
        create_table(target, table),
        target.data
    )
}

/// The migrations `first` and `second`, each of which creates the table of its name.
pub(super) fn two_tables(target: &Target) -> [(&'static str, String); 2] {
    [
        ("0001_first.sql", table_with_a_down(target, "first")),
        ("0002_second.sql", table_with_a_down(target, "second")),
    ]
}

/// Checks the status and everything that the command wrote.
#[track_caller]
pub(super) fn ran_as(ran: &Ran, status: ExitCode, out: &str, err: &str) {
    assert_eq!(ran.err, err);
    assert_eq!(ran.out, out);
    assert_eq!(ran.status, status);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn an_up_applies_every_pending_migration_lists_each_one_and_records_its_label() {
    let target = Target::new().await;
    let data = &target.data;
    let files = two_tables(&target);
    let folder = folder_with("up-all", &target.ledger, &files);
    let url = server_url();

    let arguments = typed_with_folder(&folder, "up", &["--label", " Release 7 "]);
    let ran = run_apart(tool(), &arguments).await;

    let out = format!("server: {url}\napplied 1 first\napplied 2 second\napplied 2 migrations\n");
    ran_as(&ran, ExitCode::SUCCESS, &out, "");
    let written = target.written_by(BUILD, " Release 7 ").await;
    let source = target.source(&files);
    let rows_of = |start: u64, migration: &Migration| {
        let name = migration.name();
        let row = |seq, kind| written.row(seq, kind, migration.version().get(), name);
        [
            row(start, "started").statement("up", 1, &create_table(&target, name)),
            row(start + 1, "finished").statement("up", 1, ""),
            StoredRow {
                checksum: migration.checksum().to_string(),
                down: vec![format!("DROP TABLE {data}.{name}")],
                ..row(start + 2, "applied")
            },
        ]
    };
    let [first, second] = source.migrations() else {
        panic!("the source of the test holds two migrations");
    };
    let expected = [rows_of(1, first), rows_of(4, second)].concat();
    assert_eq!(target.rows_without_times().await, expected);
    assert!(target.has_table(data, "first").await && target.has_table(data, "second").await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn up_to_stops_at_the_version_that_it_names() {
    let target = Target::new().await;
    let data = &target.data;
    let source = target.source(&two_tables(&target));
    let url = server_url();

    let arguments = typed("up", &["--database", data, "--to", "1"]);
    let ran = run_apart(program_of(source), &arguments).await;

    let out = format!("server: {url}\ndatabase: {data}\napplied 1 first\napplied 1 migration\n");
    ran_as(&ran, ExitCode::SUCCESS, &out, "");
    assert!(target.has_table(data, "first").await);
    assert!(!target.has_table(data, "second").await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn an_up_with_nothing_to_do_says_so_and_names_the_versions_that_put_the_target_ahead() {
    let target = Target::new().await;
    let [first, second] = two_tables(&target);
    let files = [
        first,
        second,
        ("0003_third.sql", table_with_a_down(&target, "third")),
    ];
    target.up(&files).await;
    let rows = target.rows().await;
    let url = server_url();

    let whole = folder_with("up-nothing", &target.ledger, &files);
    let ran = run_apart(tool(), &typed_with_folder(&whole, "up", &[])).await;
    let out = format!("server: {url}\nnothing to apply\n");
    ran_as(&ran, ExitCode::SUCCESS, &out, "");

    let older = folder_with("up-ahead", &target.ledger, &files[..1]);
    let ran = run_apart(tool(), &typed_with_folder(&older, "up", &[])).await;
    let out = format!(
        "server: {url}\n\
         the target is ahead of the source; applied migrations with no file: 2, 3\n\
         nothing to apply\n"
    );
    ran_as(&ran, ExitCode::SUCCESS, &out, "");
    assert_eq!(target.rows().await, rows);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_statement_that_fails_ends_the_up_with_the_error_of_the_library() {
    let target = Target::new().await;
    let data = &target.data;
    let create = create_table(&target, "first");
    let files = [(
        "0001_first.sql",
        format!("{create};\nINSERT INTO {data}.missing SELECT 1;\n-- housemartin:irreversible\n"),
    )];
    let folder = folder_with("up-fails", &target.ledger, &files);

    let ran = run_apart(tool(), &typed_with_folder(&folder, "up", &[])).await;

    let rows = target.rows().await;
    assert_eq!(rows.len(), 4);
    let unknown = &rows[3];
    assert_eq!(unknown.kind, "unknown");
    let error = RunError::StatementFailed {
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
    let options = source_and_url(&folder);
    let hint = resolve_hint("housemartin", (1, "up", 2), &options);
    let err = format!("error (statement-failed): {error}\n{hint}");
    ran_as(&ran, ExitCode::FAILURE, "", &err);
    assert!(target.has_table(data, "first").await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_statement_that_the_server_cannot_parse_is_the_error_of_the_up_and_of_its_dry_run() {
    let target = Target::new().await;
    let files = [
        ("0001_first.sql", table_with_a_down(&target, "first")),
        (
            "0002_second.sql",
            String::from("SELECT 1;\nTHIS IS NOT SQL;\n-- housemartin:irreversible\n"),
        ),
    ];
    let folder = folder_with("up-not-parsed", &target.ledger, &files);
    let error = housemartin::runner!(target.client.clone(), target.source(&files))
        .dry_run_up(UpCommand::All)
        .await
        .expect_err("a statement does not parse");
    let err = format!("error (statement-not-parsed): {error}\n");

    let dry_run = typed_with_folder(&folder, "up", &["--dry-run"]);
    let ran = run_apart(tool(), &dry_run).await;

    ran_as(&ran, ExitCode::FAILURE, "", &err);
    assert!(!target.has_database(&target.ledger).await);

    let ran = run_apart(tool(), &typed_with_folder(&folder, "up", &[])).await;

    ran_as(&ran, ExitCode::FAILURE, "", &err);
    assert_eq!(target.rows().await, []);
    assert!(!target.has_table(&target.data, "first").await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_dry_run_of_an_up_prints_the_plan_with_its_statements_and_creates_nothing() {
    let target = Target::new().await;
    let data = &target.data;
    let files = [
        (
            "0001_first.sql",
            format!(
                "CREATE TABLE {data}.first\n(\n    id UInt64\n)\nENGINE = MergeTree ORDER BY id;\n\
                 ALTER TABLE {data}.first ADD COLUMN note String;\n\
                 -- housemartin:down\nDROP TABLE {data}.first;\n"
            ),
        ),
        ("0002_second.sql", table_with_a_down(&target, "second")),
    ];
    let folder = folder_with("up-dry-run", &target.ledger, &files);
    let url = server_url();
    let first = format!(
        "would apply 1 first\n\
         \x20 statement 1:\n\
         \x20   CREATE TABLE {data}.first\n\
         \x20   (\n\
         \x20       id UInt64\n\
         \x20   )\n\
         \x20   ENGINE = MergeTree ORDER BY id\n\
         \x20 statement 2:\n\
         \x20   ALTER TABLE {data}.first ADD COLUMN note String\n"
    );
    let second = format!(
        "would apply 2 second\n\
         \x20 statement 1:\n\
         \x20   {}\n",
        create_table(&target, "second")
    );

    let dry_run = typed_with_folder(&folder, "up", &["--dry-run"]);
    let ran = run_apart(tool(), &dry_run).await;

    let out =
        format!("server: {url}\n{first}{second}would apply 2 migrations; nothing was changed\n");
    ran_as(&ran, ExitCode::SUCCESS, &out, "");

    let to_one = typed_with_folder(&folder, "up", &["--dry-run", "--to", "1"]);
    let ran = run_apart(tool(), &to_one).await;

    let out = format!("server: {url}\n{first}would apply 1 migration; nothing was changed\n");
    ran_as(&ran, ExitCode::SUCCESS, &out, "");
    assert!(!target.has_database(&target.ledger).await);
    assert!(!target.has_table(data, "first").await);
}

#[test]
fn up_and_down_refuse_an_address_before_any_request_as_status_does() {
    let address = "ftp://127.0.0.1:1/";
    let err = "error (unsupported-scheme): the address `ftp://127.0.0.1:1/` does not start with `http://` or `https://`; give an address such as `http://localhost:8123`\n";

    // A dry run only reads, so nothing is changed if a bug sends the command to the default address.
    for command in [&["up", "--dry-run"][..], &["down", "1", "--dry-run"]] {
        let arguments = [command, &["--url", address]].concat();

        let ran = run(&program(), &arguments);

        ran_as(&ran, ExitCode::FAILURE, "", err);
    }
}
