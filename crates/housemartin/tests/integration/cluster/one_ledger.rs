//! One ledger and one lock for every server of a named cluster.

use std::num::NonZeroU64;

use housemartin::{DownCommand, ListedState, Mark, RunError, UpCommand};

use super::{
    cluster_name, count_on, execute, rows_on, runner_on, servers, table_on_cluster, target,
};
use crate::target::{LOCK_BY_HAND, Target, holder_by_hand};

/// Checks that each server has a replica of the ledger and the same rows as the first.
async fn assert_one_ledger(target: &Target) {
    let replicas = format!(
        "SELECT toUInt64(total_replicas) FROM system.replicas WHERE database = '{}' \
         AND table = 'ledger'",
        target.ledger
    );
    let rows = rows_on(&servers()[0], target).await;
    for server in servers() {
        assert_eq!(count_on(&server, &replicas).await, 3);
        assert_eq!(rows_on(&server, target).await, rows);
    }
}

/// Checks that no server has the table of the lock.
async fn assert_no_lock(target: &Target) {
    let locks = format!(
        "SELECT count() FROM system.tables WHERE database = '{}' AND name = 'lock'",
        target.ledger
    );
    for server in servers() {
        assert_eq!(count_on(&server, &locks).await, 0);
    }
}

#[tokio::test]
#[ignore = "needs a ClickHouse cluster"]
async fn every_server_has_the_one_ledger_and_reads_each_row_at_once() {
    let servers = servers();
    let target = target().await;
    let names: Vec<String> = (2..=11).map(|v| format!("{v:04}_round.sql")).collect();
    let mut files = vec![("0001_first.sql", table_on_cluster(&target, "first"))];

    runner_on(&servers[0], target.source(&files))
        .up(UpCommand::All)
        .await
        .expect("the up through the first server succeeds");

    assert_one_ledger(&target).await;
    let created: String = target
        .value(&format!(
            "SELECT create_table_query FROM system.tables WHERE database = '{}' \
             AND name = 'ledger'",
            target.ledger
        ))
        .await;
    let window = "replicated_deduplication_window_seconds = 3153600000";
    assert!(created.contains(window), "{created}");
    for (round, name) in names.iter().enumerate() {
        let text = String::from("SELECT 1;\n-- housemartin:irreversible\n");
        files.push((name, text));
        let source = target.source(&files);
        runner_on(&servers[round % 3], source.clone())
            .up(UpCommand::All)
            .await
            .unwrap_or_else(|error| panic!("the up of round {round} fails: {error}"));

        let status = runner_on(&servers[(round + 1) % 3], source)
            .status()
            .await
            .unwrap_or_else(|error| panic!("the status of round {round} fails: {error}"));

        let pending = status.up_plan().map(|plan| plan.migrations().len());
        assert_eq!(pending, Ok(0), "round {round}");
    }
    assert_one_ledger(&target).await;
}

#[tokio::test]
#[ignore = "needs a ClickHouse cluster"]
async fn a_cluster_has_one_lock_and_a_statement_gets_no_setting_of_the_ledger() {
    let servers = servers();
    let target = target().await;
    let slow = String::from("SELECT sleep(3);\n-- housemartin:irreversible\n");
    let source = target.source(&[("0001_slow.sql", slow)]);
    let runner = runner_on(&servers[0], source.clone());

    let running = tokio::spawn(async move { runner.up(UpCommand::All).await });
    let query_id = format!("{}-1", target.ledger);
    let listed = format!("SELECT count() FROM system.processes WHERE query_id = '{query_id}'");
    target.wait_for(&running, &listed).await;
    let settings: (String, u8, u8, u8) = target
        .value(&format!(
            "SELECT Settings['distributed_ddl_task_timeout'], \
             mapContains(Settings, 'insert_quorum'), \
             mapContains(Settings, 'insert_quorum_parallel'), \
             mapContains(Settings, 'select_sequential_consistency') \
             FROM system.processes WHERE query_id = '{query_id}'"
        ))
        .await;
    let holder = target.lock_holder().await;
    let refused = runner_on(&servers[1], source.clone())
        .up(UpCommand::All)
        .await;
    running
        .await
        .expect("the run does not panic")
        .expect("the up succeeds");

    assert_eq!(settings, ("-1".into(), 0, 0, 0));
    let locked = RunError::Locked {
        database: target.ledger.clone(),
        holder: Box::new(holder),
    };
    assert_eq!(refused, Err(locked));
    assert_no_lock(&target).await;

    let lock = format!(
        "CREATE TABLE {}.lock ON CLUSTER {} (held UInt8) ENGINE = Null COMMENT '{LOCK_BY_HAND}'",
        target.ledger,
        cluster_name()
    );
    execute(&servers[0], &lock).await;
    runner_on(&servers[2], source)
        .unlock(&holder_by_hand())
        .await
        .expect("the unlock through another server succeeds");

    assert_no_lock(&target).await;
    for server in &servers {
        let rows = rows_on(server, &target).await;
        assert_eq!(rows.iter().filter(|row| row.kind == "unlocked").count(), 1);
    }
}

#[tokio::test]
#[ignore = "needs a ClickHouse cluster"]
async fn two_runs_at_once_through_two_servers_apply_each_statement_once() {
    let servers = servers();
    let target = target().await;
    let source = target.source(&[("0001_first.sql", table_on_cluster(&target, "first"))]);
    let first = runner_on(&servers[0], source.clone());
    let second = runner_on(&servers[1], source);

    let (first, second) = tokio::join!(first.up(UpCommand::All), second.up(UpCommand::All));

    let mut applied = 0;
    for outcome in [first, second] {
        match outcome {
            Ok(plan) => applied += plan.migrations().len(),
            Err(error) => assert_eq!(error.kind(), "locked", "{error}"),
        }
    }
    assert_eq!(applied, 1);
    assert_eq!(target.kinds().await, ["started", "finished", "applied"]);
}

#[tokio::test]
#[ignore = "needs a ClickHouse cluster"]
async fn a_down_through_one_server_reverts_what_an_up_through_another_applied() {
    let servers = servers();
    let target = target().await;
    let data = &target.data;
    let cluster = cluster_name();
    let text = format!(
        "CREATE TABLE {data}.t ON CLUSTER {cluster} (id UInt64) ENGINE = MergeTree ORDER BY id;\n\
         -- housemartin:down\n\
         DROP TABLE {data}.t ON CLUSTER {cluster};\n"
    );
    let source = target.source(&[("0001_first.sql", text)]);
    let tables = format!("SELECT count() FROM system.tables WHERE database = '{data}'");

    runner_on(&servers[0], source.clone())
        .up(UpCommand::All)
        .await
        .expect("the up succeeds");
    for server in &servers {
        assert_eq!(count_on(server, &tables).await, 1);
    }
    let reverted = runner_on(&servers[2], source)
        .down(DownCommand::Count(NonZeroU64::MIN))
        .await
        .expect("the down sees the up");

    assert_eq!(reverted.migrations().len(), 1);
    for server in &servers {
        assert_eq!(count_on(server, &tables).await, 0);
    }
    assert_one_ledger(&target).await;
}

#[tokio::test]
#[ignore = "needs a ClickHouse cluster"]
async fn a_rebuild_through_one_server_is_read_through_another() {
    let servers = servers();
    let target = target().await;
    let data = &target.data;
    let cluster = cluster_name();
    let text = format!(
        "CREATE TABLE {data}.t ON CLUSTER {cluster} (id UInt64) ENGINE = MergeTree ORDER BY id;\n\
         -- housemartin:down\n\
         DROP TABLE {data}.t ON CLUSTER {cluster};\n"
    );
    let source = target.source(&[("0001_first.sql", text)]);
    let tables = format!("SELECT count() FROM system.tables WHERE database = '{data}'");
    let runner = runner_on(&servers[0], source.clone());
    runner
        .mark(Mark::Disposable)
        .await
        .expect("the mark succeeds");
    runner.up(UpCommand::All).await.expect("the up succeeds");

    runner_on(&servers[1], source)
        .rebuild()
        .await
        .expect("the rebuild sees the mark and the up");

    assert_one_ledger(&target).await;
    assert_eq!(
        target.kinds().await,
        [
            "disposable",
            "started",
            "finished",
            "applied",
            "started",
            "finished",
            "reverted",
            "started",
            "finished",
            "applied"
        ]
    );
    for server in &servers {
        assert_eq!(count_on(server, &tables).await, 1);
    }
}

#[tokio::test]
#[ignore = "needs a ClickHouse cluster"]
async fn a_server_that_was_added_to_the_cluster_gets_the_ledger_from_the_next_run() {
    let servers = servers();
    let target = target().await;
    let mut files = vec![("0001_first.sql", table_on_cluster(&target, "first"))];
    runner_on(&servers[0], target.source(&files))
        .up(UpCommand::All)
        .await
        .expect("the first up succeeds");
    // The third server now has nothing of the ledger, like a server that was just added.
    let drop = format!("DROP DATABASE {} SYNC", target.ledger);
    execute(&servers[2], &drop).await;

    files.push(("0002_second.sql", table_on_cluster(&target, "second")));
    runner_on(&servers[0], target.source(&files))
        .up(UpCommand::All)
        .await
        .expect("the next up succeeds");

    assert_one_ledger(&target).await;
    assert_no_lock(&target).await;
}

#[tokio::test]
#[ignore = "needs a ClickHouse cluster"]
async fn an_adopt_through_one_server_is_read_as_applied_through_another() {
    let servers = servers();
    let target = target().await;
    let source = target.source(&[("0001_first.sql", table_on_cluster(&target, "first"))]);

    runner_on(&servers[0], source.clone())
        .adopt(1)
        .await
        .expect("the adopt through the first server succeeds");
    let status = runner_on(&servers[1], source)
        .status()
        .await
        .expect("the status through another server succeeds");

    let states: Vec<ListedState> = status
        .listing()
        .migrations()
        .iter()
        .map(|migration| migration.state())
        .collect();
    assert_eq!(states, [ListedState::Applied]);
    assert_one_ledger(&target).await;
    assert_eq!(target.kinds().await, ["adopted"]);
    let tables = format!(
        "SELECT count() FROM system.tables WHERE database = '{}'",
        target.data
    );
    for server in &servers {
        assert_eq!(count_on(server, &tables).await, 0);
    }
}

#[tokio::test]
#[ignore = "needs a ClickHouse cluster"]
async fn a_mark_through_one_server_is_read_through_another() {
    let servers = servers();
    let target = target().await;

    let wrote = runner_on(&servers[0], target.source(&[]))
        .mark(Mark::Disposable)
        .await;
    let status = runner_on(&servers[1], target.source(&[]))
        .status()
        .await
        .expect("the status through another server succeeds");

    assert_eq!(wrote, Ok(true));
    assert!(status.ledger().is_disposable());
    assert_one_ledger(&target).await;
}
