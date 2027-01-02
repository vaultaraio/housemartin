//! `down` against a real server: what it shows, what it reverts and what is wrong usage.

use std::process::ExitCode;

use housemartin::{Mark, PlanError, RunError};

use crate::command_line::hint::{source_and_url, unlock_hint};
use crate::command_line::{
    BUILD, folder_with, program_of, ran_as, run, run_apart, run_apart_refusing_output, server_url,
    table_with_a_down, tool, two_tables, typed, typed_with_folder,
};
use crate::target::{LOCK_BY_HAND, Target, holder_by_hand};

/// What a `down` that goes on to its run shows for these migrations, each a table with a down, in
/// the order in which they would be reverted.
pub(super) fn shown_plan(target: &Target, migrations: &[(u64, &str)]) -> String {
    let mut text = format!("server: {}\n", server_url());
    for (version, name) in migrations {
        text += &format!(
            "would revert {version} {name}\n\x20 statement 1:\n\x20   DROP TABLE {}.{name}\n",
            target.data
        );
    }
    let noun = if migrations.len() == 1 {
        "migration"
    } else {
        "migrations"
    };
    text + &format!("would revert {} {noun}\n", migrations.len())
}

/// What a dry run of a `down` shows: [`shown_plan`], whose last line also says that nothing was
/// changed, because no run follows it.
fn dry_run_plan(target: &Target, migrations: &[(u64, &str)]) -> String {
    let shown = shown_plan(target, migrations);
    format!("{}; nothing was changed\n", shown.trim_end())
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn an_interrupted_count_advises_a_preview_to_the_original_version() {
    let target = Target::new().await;
    let (data, ledger) = (&target.data, &target.ledger);
    let folder = folder_with("interrupted down", ledger, &[]);
    let source = "../../conformance/plan/up-some-applied/source";
    for entry in std::fs::read_dir(source).expect("the three migrations") {
        let entry = entry.expect("a migration file");
        std::fs::copy(entry.path(), folder.path.join(entry.file_name()))
            .expect("a copy for this ledger");
    }
    let typed = |command: &str, options: &[&str]| {
        let server = ["--database", data, "--user", "default"];
        typed_with_folder(&folder, command, &[&server[..], options].concat())
    };
    let up = run_apart(tool(), &typed("up", &[])).await;
    assert_eq!(up.status, ExitCode::SUCCESS, "{}", up.err);
    let table = format!("{ledger}.ledger");
    target
        .execute(&format!(
            "ALTER TABLE {table} ADD CONSTRAINT interrupted CHECK seq != 13"
        ))
        .await;

    let failed = run_apart(tool(), &typed("down", &["2", "--yes"])).await;

    assert_eq!(failed.status, ExitCode::FAILURE);
    let options = format!(
        "{} --user default --database {data}",
        source_and_url(&folder)
    );
    for part in [
        "error (request-failed)",
        "Code: 469.",
        "confirmed reverted versions [3] (1 of 2)",
        &format!("housemartin status{options}"),
        &format!("housemartin down --to 1 --dry-run{options}"),
    ] {
        assert!(failed.err.contains(part), "{}", failed.err);
    }
    // The source path itself can contain the word "resolve".
    let advice = failed.err.replace(&options, "");
    for unsafe_command in ["run the command again", "down 2", "--yes", "resolve"] {
        assert!(!advice.contains(unsafe_command), "{}", failed.err);
    }
    let rows = target.rows().await;
    assert_eq!(rows.len(), 12);
    assert_eq!((rows[11].version, rows[11].kind.as_str()), (3, "reverted"));
    let status = run_apart(tool(), &typed("status", &[])).await;
    assert_eq!(status.status, ExitCode::SUCCESS);
    assert!(status.out.contains("lock: none"));
    assert!(status.out.contains("1  create_trades  applied"));
    assert!(target.has_table(data, "trades").await);

    target
        .execute(&format!("ALTER TABLE {table} DROP CONSTRAINT interrupted"))
        .await;
    let preview = run_apart(tool(), &typed("down", &["--to", "1", "--dry-run"])).await;
    assert_eq!(preview.status, ExitCode::SUCCESS, "{}", preview.err);
    assert!(preview.out.contains("would revert 2 add_note"));
    assert!(
        preview
            .out
            .contains("would revert 1 migration; nothing was changed")
    );
    assert!(!preview.out.contains("DROP TABLE"));
    assert_eq!(target.rows().await, rows);

    let finished = run_apart(tool(), &typed("down", &["--to", "1", "--yes"])).await;
    assert_eq!(finished.status, ExitCode::SUCCESS, "{}", finished.err);
    assert!(target.has_table(data, "trades").await);
    let state = target.state().await;
    let applied: Vec<_> = state
        .migrations()
        .iter()
        .filter_map(|(version, migration)| migration.applied().map(|_| version.get()))
        .collect();
    assert_eq!(applied, [1]);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn down_with_a_count_and_yes_reverts_that_many_asks_nothing_and_records_its_label() {
    let target = Target::new().await;
    let data = &target.data;
    let files = two_tables(&target);
    target.up(&files).await;
    let rows_of_the_up = target.rows().await.len();
    let folder = folder_with("down-count", &target.ledger, &files);

    let arguments = typed_with_folder(&folder, "down", &["1", "--yes", "--label", " Night 4 "]);
    let ran = run_apart(tool(), &arguments).await;

    let shown = shown_plan(&target, &[(2, "second")]);
    let out = format!("{shown}reverted 2 second\nreverted 1 migration\n");
    ran_as(&ran, ExitCode::SUCCESS, &out, "");
    let written = target.written_by(BUILD, " Night 4 ").await;
    let row = |seq, kind| written.row(seq, kind, 2, "second");
    let drop = format!("DROP TABLE {data}.second");
    let expected = [
        row(7, "started").statement("down", 1, &drop),
        row(8, "finished").statement("down", 1, ""),
        row(9, "reverted"),
    ];
    assert_eq!(
        target.rows_without_times().await[rows_of_the_up..],
        expected
    );
    assert!(target.has_table(data, "first").await);
    assert!(!target.has_table(data, "second").await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_down_on_a_disposable_target_asks_no_question() {
    let target = Target::new().await;
    let files = two_tables(&target);
    target.up(&files).await;
    housemartin::runner!(target.client.clone(), target.source(&files))
        .mark(Mark::Disposable)
        .await
        .expect("the mark succeeds");
    let folder = folder_with("down-disposable", &target.ledger, &files);

    // The tool has no terminal and gets no `--yes`, so a question would refuse the `down`.
    let ran = run_apart(tool(), &typed_with_folder(&folder, "down", &["1"])).await;

    let shown = shown_plan(&target, &[(2, "second")]);
    let out = format!("{shown}reverted 2 second\nreverted 1 migration\n");
    ran_as(&ran, ExitCode::SUCCESS, &out, "");
    assert!(!target.has_table(&target.data, "second").await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_down_with_nothing_applied_says_so_and_asks_nothing() {
    let target = Target::new().await;
    let folder = folder_with("down-nothing", &target.ledger, &two_tables(&target));
    let url = server_url();

    let ran = run_apart(tool(), &typed_with_folder(&folder, "down", &["--to", "0"])).await;

    let out = format!("server: {url}\nnothing to revert; nothing was changed\n");
    ran_as(&ran, ExitCode::SUCCESS, &out, "");
    assert!(!target.has_database(&target.ledger).await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_dry_run_of_a_down_prints_the_plan_asks_nothing_and_reverts_nothing() {
    let target = Target::new().await;
    let files = two_tables(&target);
    target.up(&files).await;
    let rows = target.rows().await;
    let program = program_of(target.source(&files));

    let ran = run_apart(program, &typed("down", &["--to", "1", "--dry-run"])).await;

    ran_as(
        &ran,
        ExitCode::SUCCESS,
        &dry_run_plan(&target, &[(2, "second")]),
        "",
    );
    assert_eq!(target.rows().await, rows);
    assert!(target.has_table(&target.data, "second").await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_down_that_would_revert_an_irreversible_migration_ends_with_the_error_of_the_plan() {
    let target = Target::new().await;
    let files = [
        ("0001_first.sql", table_with_a_down(&target, "first")),
        (
            "0002_second.sql",
            String::from("SELECT 1;\n-- housemartin:irreversible\n"),
        ),
    ];
    target.up(&files).await;
    let rows = target.rows().await;
    let folder = folder_with("down-irreversible", &target.ledger, &files);

    let ran = run_apart(tool(), &typed_with_folder(&folder, "down", &["2"])).await;

    let error = PlanError::IrreversibleMigration { version: 2 };
    let err = format!("error (irreversible-migration): {error}\n");
    ran_as(&ran, ExitCode::FAILURE, "", &err);
    assert_eq!(target.rows().await, rows);
    assert!(target.has_table(&target.data, "first").await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_down_whose_plan_cannot_be_printed_asks_nothing_and_reverts_nothing() {
    let target = Target::new().await;
    let files = two_tables(&target);
    target.up(&files).await;
    let rows = target.rows().await;
    let folder = folder_with("down-not-written", &target.ledger, &files);
    // With `--yes` nothing but the failed write can stop the command before it reverts.
    let arguments = typed_with_folder(&folder, "down", &["1", "--yes"]);

    let (status, err) = run_apart_refusing_output(&folder, arguments).await;

    assert_eq!(status, ExitCode::FAILURE);
    assert!(err.starts_with("error (output-not-written): "), "{err}");
    assert_eq!(target.rows().await, rows);
    assert!(target.has_table(&target.data, "second").await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_down_that_the_lock_refuses_after_its_plan_ends_with_the_error_of_the_run() {
    let target = Target::new().await;
    let files = two_tables(&target);
    target.up(&files).await;
    let rows = target.rows().await;
    let folder = folder_with("down-locked", &target.ledger, &files);
    // The dry run does not look at the lock, so the plan is printed before the run is refused.
    target.lock_by_hand(LOCK_BY_HAND).await;

    let arguments = typed_with_folder(&folder, "down", &["1", "--yes"]);
    let ran = run_apart(tool(), &arguments).await;

    let error = RunError::Locked {
        database: target.ledger.clone(),
        holder: Box::new(holder_by_hand()),
    };
    let options = source_and_url(&folder);
    let hint = unlock_hint("housemartin", &holder_by_hand().since, &options);
    let err = format!("error (locked): {error}\n{hint}");
    ran_as(
        &ran,
        ExitCode::FAILURE,
        &shown_plan(&target, &[(2, "second")]),
        &err,
    );
    assert_eq!(target.rows().await, rows);
    assert_eq!(target.lock_comment().await, LOCK_BY_HAND);
    assert!(target.has_table(&target.data, "second").await);
}

#[test]
fn down_with_neither_a_count_nor_a_version_or_with_both_is_wrong_usage() {
    let tool = tool();
    // Each case: what a person typed after `down`, and what the message must hold. The parser
    // prints no usage line for a value that it cannot read.
    let cases: [(&[&str], &[&str]); 3] = [
        (&[], &["Usage:", "<COUNT>"]),
        (&["1", "--to", "1"], &["Usage:", "cannot be used with"]),
        (&["0"], &["invalid value '0'"]),
    ];

    for (options, held) in cases {
        let arguments = [&["down", "--url", "http://127.0.0.1:1/"], options].concat();

        let ran = run(&tool, &arguments);

        assert_eq!(ran.status, ExitCode::from(2), "{options:?}");
        assert_eq!(ran.out, "", "{options:?}");
        for text in held {
            assert!(ran.err.contains(text), "{options:?}: {}", ran.err);
        }
        assert_eq!(
            ran.err.contains("Usage:"),
            held.contains(&"Usage:"),
            "{options:?}: {}",
            ran.err
        );
    }
}
