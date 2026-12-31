//! A status of a target on which an `up` would be refused: each reason under its entry, and the
//! marks of an applied migration with no file.

use std::ffi::OsString;
use std::num::NonZeroU64;

use housemartin::{DownCommand, PlanError, Runner, Section, UpCommand};

use super::shown::{Shown, ShownMigration, ShownReason, ShownUp, assert_shows, migration, server};
use super::{irreversible, timestamp_source, up};
use crate::command_line::hint::{indented, resolve_hint, source_and_url};
use crate::command_line::{
    folder_with, program_of, run_apart, server_url, tool, typed_with_folder,
};
use crate::target::{LOCK_BY_HAND, Target};

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_statement_that_waits_for_a_person_is_shown_under_its_migration() {
    let target = Target::new().await;
    let (ledger, data) = (&target.ledger, &target.data);
    let create = |table: &str| {
        format!("CREATE TABLE {data}.{table} (id UInt64) ENGINE = MergeTree ORDER BY id")
    };
    let fails = format!("INSERT INTO {data}.missing SELECT 1");
    let files = |second_first: &str| {
        [
            ("0001_first.sql", irreversible("SELECT 1")),
            (
                "0002_second.sql",
                irreversible(&format!("{};\n{fails}", create(second_first))),
            ),
            ("0003_third.sql", irreversible("SELECT 1")),
        ]
    };
    housemartin::runner!(target.client.clone(), target.source(&files("t")))
        .up(UpCommand::All)
        .await
        .expect_err("the second statement names a table that does not exist");
    let folder = folder_with("status-waiting", ledger, &files("changed"));
    let url = server_url();
    let waiting = PlanError::StatementWaitingForAPerson {
        version: 2,
        section: Section::Up,
        position: 2,
    };
    let changed = PlanError::DoneStatementChanged {
        version: 2,
        position: 1,
    };
    let options = source_and_url(&folder);
    let revision = target.revision().await.to_string();
    let hint = resolve_hint("housemartin", (2, "up", 2, &revision), &options);
    // The hint stands under the reason of the wait, and the other reason has none.
    let hint = indented(&hint, "     ");

    let text = format!(
        "server: {url}\n\
         ledger database: {ledger}\n\
         ledger revision: {revision}\n\
         lock: none\n\
         migrations:\n\
         \x20 1  first   applied\n\
         \x20 2  second  partly-applied\n\
         \x20    {waiting}\n\
         {hint}\
         \x20    {changed}\n\
         \x20 3  third   pending\n\
         an up would be refused (statement-waiting-for-a-person): {waiting}\n"
    );
    let reason_of_the_wait = || ShownReason {
        version: Some(2),
        section: Some("up".into()),
        position: Some(2),
        ..ShownReason::of(&waiting)
    };
    let expected = Shown {
        server: server(),
        ledger_database: ledger.clone(),
        revision: Some(revision),
        lock_guarded: false,
        lock: None,
        migrations: vec![
            migration(1, "first", Some("0001_first.sql"), "applied"),
            ShownMigration {
                reasons: vec![
                    reason_of_the_wait(),
                    ShownReason {
                        version: Some(2),
                        position: Some(1),
                        ..ShownReason::of(&changed)
                    },
                ],
                ..migration(2, "second", Some("0002_second.sql"), "partly-applied")
            },
            migration(3, "third", Some("0003_third.sql"), "pending"),
        ],
        up: ShownUp::Refused {
            reason: reason_of_the_wait(),
        },
    };

    let args = typed_with_folder(&folder, "status", &[]);
    assert_shows(tool, &args, &text, &expected).await;
    target.lock_by_hand(LOCK_BY_HAND).await;
    let locked = run_apart(tool(), &args).await;
    assert!(locked.out.contains("unlock --lock-id"), "{}", locked.out);
    assert!(!locked.out.contains(" resolve --"));
    target.drop_lock().await;
    target
        .execute(&format!(
            "CREATE TABLE {ledger}.lock_guard (held UInt8) ENGINE = Null"
        ))
        .await;
    let guarded = run_apart(tool(), &args).await;
    assert!(guarded.out.contains("lock guard: held"), "{}", guarded.out);
    assert!(!guarded.out.contains(" resolve --"));
    assert!(!guarded.out.contains(" unlock --"));
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn an_applied_migration_with_no_file_is_marked() {
    let target = Target::new().await;
    let ledger = &target.ledger;
    let file = |name, sql| (name, irreversible(sql));
    let applied = [
        file("0010_first.sql", "SELECT 1"),
        file("0020_second.sql", "SELECT 1"),
        file("0030_third.sql", "SELECT 1"),
    ];
    up(&target, timestamp_source(&target, &applied)).await;
    let source = timestamp_source(
        &target,
        &[
            file("0005_new.sql", "SELECT 1"),
            file("0020_second.sql", "SELECT 2"),
        ],
    );
    let url = server_url();
    let arguments = ["status", "--url", &url].map(OsString::from);
    let below = PlanError::PendingBelowApplied {
        version: 5,
        file: "0005_new.sql".into(),
        highest_applied: 30,
    };
    let missing = PlanError::AppliedMigrationMissing {
        version: 10,
        name: "first".into(),
    };
    let changed = PlanError::AppliedMigrationChanged {
        version: 20,
        file: "0020_second.sql".into(),
    };

    let revision = target.revision().await.to_string();
    let text = format!(
        "server: {url}\n\
         ledger database: {ledger}\n\
         ledger revision: {revision}\n\
         lock: none\n\
         migrations:\n\
         \x20  5  new     pending\n\
         \x20     {below}\n\
         \x20 10  first   applied  no file\n\
         \x20     {missing}\n\
         \x20 20  second  applied\n\
         \x20     {changed}\n\
         \x20 30  third   applied  no file  ahead\n\
         an up would be refused (pending-below-applied): {below}\n"
    );
    let reason_below = || ShownReason {
        version: Some(5),
        file: Some("0005_new.sql".into()),
        highest_applied: Some(30),
        ..ShownReason::of(&below)
    };
    let expected = Shown {
        server: server(),
        ledger_database: ledger.clone(),
        revision: Some(revision),
        lock_guarded: false,
        lock: None,
        migrations: vec![
            ShownMigration {
                reasons: vec![reason_below()],
                ..migration(5, "new", Some("0005_new.sql"), "pending")
            },
            ShownMigration {
                reasons: vec![ShownReason {
                    version: Some(10),
                    name: Some("first".into()),
                    ..ShownReason::of(&missing)
                }],
                ..migration(10, "first", None, "applied")
            },
            ShownMigration {
                reasons: vec![ShownReason {
                    version: Some(20),
                    file: Some("0020_second.sql".into()),
                    ..ShownReason::of(&changed)
                }],
                ..migration(20, "second", Some("0020_second.sql"), "applied")
            },
            ShownMigration {
                ahead: true,
                ..migration(30, "third", None, "applied")
            },
        ],
        up: ShownUp::Refused {
            reason: reason_below(),
        },
    };

    assert_shows(|| program_of(source.clone()), &arguments, &text, &expected).await;
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_migration_that_a_down_left_partway_is_listed_as_partly_reverted() {
    let target = Target::new().await;
    let (ledger, data) = (&target.ledger, &target.data);
    let file = format!(
        "CREATE TABLE {data}.t (id UInt64) ENGINE = MergeTree ORDER BY id;\n\
         -- housemartin:down\n\
         DROP TABLE {data}.t;\n\
         INSERT INTO {data}.missing SELECT 1;\n"
    );
    let files = [("0001_first.sql", file)];
    target.up(&files).await;
    Runner::new(target.client.clone(), target.source(&files), "a test")
        .down(DownCommand::Count(NonZeroU64::MIN))
        .await
        .expect_err("the second statement of the down names a table that does not exist");
    let folder = folder_with("status-partly-reverted", ledger, &files);
    let url = server_url();
    let waiting = PlanError::StatementWaitingForAPerson {
        version: 1,
        section: Section::Down,
        position: 2,
    };
    let reverted = PlanError::MigrationPartlyReverted { version: 1 };
    let options = source_and_url(&folder);
    let revision = target.revision().await.to_string();
    let hint = resolve_hint("housemartin", (1, "down", 2, &revision), &options);
    let hint = indented(&hint, "     ");

    let text = format!(
        "server: {url}\n\
         ledger database: {ledger}\n\
         ledger revision: {revision}\n\
         lock: none\n\
         migrations:\n\
         \x20 1  first  partly-reverted\n\
         \x20    {waiting}\n\
         {hint}\
         \x20    {reverted}\n\
         an up would be refused (statement-waiting-for-a-person): {waiting}\n"
    );
    let reason_of_the_wait = || ShownReason {
        version: Some(1),
        section: Some("down".into()),
        position: Some(2),
        ..ShownReason::of(&waiting)
    };
    let expected = Shown {
        server: server(),
        ledger_database: ledger.clone(),
        revision: Some(revision),
        lock_guarded: false,
        lock: None,
        migrations: vec![ShownMigration {
            reasons: vec![
                reason_of_the_wait(),
                ShownReason {
                    version: Some(1),
                    ..ShownReason::of(&reverted)
                },
            ],
            ..migration(1, "first", Some("0001_first.sql"), "partly-reverted")
        }],
        up: ShownUp::Refused {
            reason: reason_of_the_wait(),
        },
    };

    assert_shows(
        tool,
        &typed_with_folder(&folder, "status", &[]),
        &text,
        &expected,
    )
    .await;
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_waiting_statement_without_a_ledger_uuid_has_no_resolution_command() {
    let target = Target::new().await;
    target.create_ordinary_ledger_database().await;
    let files = [(
        "0001_first.sql",
        irreversible(&format!("INSERT INTO {}.missing SELECT 1", target.data)),
    )];
    let source = target.source(&files);
    let url = server_url();
    let runner = housemartin::runner!(target.client.clone(), source.clone());
    runner
        .up(UpCommand::All)
        .await
        .expect_err("the table is missing");
    let before = target.rows().await;
    let status = runner
        .status()
        .await
        .expect("a status needs only readable rows and binding");
    assert_eq!(status.revision(), None);
    assert_eq!(status.ledger(), &target.state().await);
    let text = run_apart(program_of(source.clone()), &["status", "--url", &url]).await;
    assert!(
        text.out.contains("ledger revision: unavailable") && text.out.contains("statement 1"),
        "{}",
        text.out
    );
    assert!(!text.out.contains(" resolve --"));
    let json = run_apart(program_of(source), &["status", "--url", &url, "--json"]).await;
    let report: Shown = serde_json::from_str(&json.out).expect("a complete report");
    assert_eq!(report.revision, None);
    assert_eq!(
        report.migrations[0].reasons[0].kind,
        "statement-waiting-for-a-person"
    );
    assert_eq!(target.rows().await, before);
}
