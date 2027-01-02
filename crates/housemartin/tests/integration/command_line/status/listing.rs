//! A status of a target that refuses no `up`: the entries with their states, the lock and what an
//! `up` would do.

use std::ffi::OsString;

use housemartin::Mark;

use super::shown::{Shown, ShownLock, ShownServer, ShownUp, assert_shows, migration, server};
use super::{irreversible, timestamp_source, two_files, up};
use crate::command_line::hint::{indented, source_and_url, unlock_hint};
use crate::command_line::{folder_with, program_of, server_url, tool, typed_with_folder};
use crate::target::{LOCK_BY_HAND, Target};

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_target_with_no_ledger_lists_every_migration_as_pending() {
    let target = Target::new().await;
    let ledger = &target.ledger;
    let folder = folder_with("status-no-ledger", ledger, &two_files());
    let url = server_url();

    let text = format!(
        "server: {url}\n\
         ledger database: {ledger}\n\
         ledger revision: unavailable\n\
         lock: none\n\
         migrations:\n\
         \x20 1  first   pending\n\
         \x20 2  second  pending\n\
         an up would apply 2 migrations\n"
    );
    let expected = Shown {
        server: server(),
        ledger_database: ledger.clone(),
        revision: None,
        lock: None,
        disposable: false,
        migrations: vec![
            migration(1, "first", Some("0001_first.sql"), "pending"),
            migration(2, "second", Some("0002_second.sql"), "pending"),
        ],
        up: ShownUp::Apply { count: 2 },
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
async fn applied_and_pending_migrations_are_listed_with_their_states() {
    let mut target = Target::new().await;
    target.client = target.client.clone().with_database(&target.data);
    let (ledger, data) = (&target.ledger, &target.data);
    let url = server_url();
    let first = ("9_first.sql", irreversible("SELECT 1"));
    let second = ("10_second_one.sql", irreversible("SELECT 1"));
    up(
        &target,
        timestamp_source(&target, std::slice::from_ref(&first)),
    )
    .await;
    let source = timestamp_source(&target, &[first, second]);
    let arguments = ["status", "--url", &url, "--database", data].map(OsString::from);

    let revision = target.revision().await.to_string();
    let text = format!(
        "server: {url}\n\
         database: {data}\n\
         ledger database: {ledger}\n\
         ledger revision: {revision}\n\
         lock: none\n\
         migrations:\n\
         \x20  9  first       applied\n\
         \x20 10  second_one  pending\n\
         an up would apply 1 migration\n"
    );
    let expected = Shown {
        server: ShownServer {
            url: url.clone(),
            database: Some(data.clone()),
            cluster: None,
        },
        ledger_database: ledger.clone(),
        revision: Some(revision),
        lock: None,
        disposable: false,
        migrations: vec![
            migration(9, "first", Some("9_first.sql"), "applied"),
            migration(10, "second_one", Some("10_second_one.sql"), "pending"),
        ],
        up: ShownUp::Apply { count: 1 },
    };

    assert_shows(|| program_of(source.clone()), &arguments, &text, &expected).await;
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_lock_that_is_held_is_shown_with_its_four_values() {
    let target = Target::new().await;
    let ledger = &target.ledger;
    target.up(&two_files()).await;
    target.lock_by_hand(LOCK_BY_HAND).await;
    let folder = folder_with("status-lock", ledger, &two_files());
    let url = server_url();
    let options = source_and_url(&folder);
    let hint = unlock_hint("housemartin", "2026-01-02 03:04:05.006", &options);
    let hint = indented(&hint, "  ");

    let revision = target.revision().await.to_string();
    let text = format!(
        "server: {url}\n\
         ledger database: {ledger}\n\
         ledger revision: {revision}\n\
         lock: held by user `someone` since 2026-01-02 03:04:05.006 UTC, build `another 1.0`, \
         label `by hand`; `up`, `down` and `resolve` are refused while it is held\n\
         {hint}\
         migrations:\n\
         \x20 1  first   applied\n\
         \x20 2  second  applied\n\
         an up has nothing to do\n"
    );
    let expected = Shown {
        server: server(),
        ledger_database: ledger.clone(),
        revision: Some(revision),
        lock: Some(ShownLock {
            user: "someone".into(),
            since: "2026-01-02 03:04:05.006".into(),
            build: "another 1.0".into(),
            label: "by hand".into(),
        }),
        disposable: false,
        migrations: vec![
            migration(1, "first", Some("0001_first.sql"), "applied"),
            migration(2, "second", Some("0002_second.sql"), "applied"),
        ],
        up: ShownUp::NothingToDo,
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
async fn a_disposable_target_shows_its_mark() {
    let target = Target::new().await;
    let ledger = &target.ledger;
    target.up(&two_files()).await;
    housemartin::runner!(target.client.clone(), target.source(&two_files()))
        .mark(Mark::Disposable)
        .await
        .expect("the mark succeeds");
    let folder = folder_with("status-disposable", ledger, &two_files());
    let url = server_url();

    let revision = target.revision().await.to_string();
    let text = format!(
        "server: {url}\n\
         ledger database: {ledger}\n\
         ledger revision: {revision}\n\
         lock: none\n\
         mark: disposable; `down` reverts with no question, and `rebuild` is allowed\n\
         migrations:\n\
         \x20 1  first   applied\n\
         \x20 2  second  applied\n\
         an up has nothing to do\n"
    );
    let expected = Shown {
        server: server(),
        ledger_database: ledger.clone(),
        revision: Some(revision),
        lock: None,
        disposable: true,
        migrations: vec![
            migration(1, "first", Some("0001_first.sql"), "applied"),
            migration(2, "second", Some("0002_second.sql"), "applied"),
        ],
        up: ShownUp::NothingToDo,
    };

    assert_shows(
        tool,
        &typed_with_folder(&folder, "status", &[]),
        &text,
        &expected,
    )
    .await;
}
