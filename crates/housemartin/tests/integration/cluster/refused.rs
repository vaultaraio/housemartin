//! Where a ledger would not hold for every server, a command ends before it changes anything.

use std::future::Future;
use std::num::NonZeroU64;
use std::time::Duration;

use clickhouse::Client;
use housemartin::{
    DownCommand, LedgerRevision, Resolution, RunError, Section, StatementToResolve, UpCommand,
};

use super::{
    cluster_name, cluster_with_no_server, count_on, execute, runner_on, servers, table_on_cluster,
    target,
};
use crate::target::{Target, holder_by_hand};

/// Checks that no server has the ledger's database.
async fn assert_no_ledger(target: &Target) {
    let sql = format!(
        "SELECT count() FROM system.databases WHERE name = '{}'",
        target.ledger
    );
    for server in servers() {
        assert_eq!(count_on(&server, &sql).await, 0);
    }
}

/// A run that got as far as its first statement for every server would wait without limit.
async fn refused<T: std::fmt::Debug>(run: impl Future<Output = Result<T, RunError>>) -> RunError {
    let outcome = tokio::time::timeout(Duration::from_secs(30), run)
        .await
        .unwrap_or_else(|_| panic!("the run waits in place of being refused"));
    match outcome {
        Err(error) => error,
        Ok(value) => panic!("the run is not refused: {value:?}"),
    }
}

/// What the refusal says to a person, or nothing when there is none.
fn message_of<T>(run: &Result<T, RunError>) -> String {
    run.as_ref()
        .err()
        .map(ToString::to_string)
        .unwrap_or_default()
}

#[tokio::test]
#[ignore = "needs a ClickHouse cluster"]
async fn a_run_on_a_cluster_with_a_server_that_does_not_answer_changes_nothing() {
    let (cluster, address) = cluster_with_no_server();
    let target = target().await;
    // A profile can set this, and the server that does not answer must still count.
    let client = target
        .client
        .clone()
        .with_setting("skip_unavailable_shards", "1");
    let source = target.source(&[("0001_first.sql", table_on_cluster(&target, "first"))]);
    let runner = housemartin::runner!(client, source).with_cluster(&cluster);
    let statement = StatementToResolve {
        version: 1,
        section: Section::Up,
        position: 1,
    };
    let revision: LedgerRevision = "12345678-1234-1234-1234-123456789abc:7"
        .parse()
        .expect("the revision is well formed");
    let holder = holder_by_hand();

    let errors = [
        refused(runner.up(UpCommand::All)).await,
        refused(runner.down(DownCommand::Count(NonZeroU64::MIN))).await,
        refused(runner.resolve(statement, Resolution::Ran, revision)).await,
        refused(runner.unlock(&holder)).await,
    ];

    for error in errors {
        assert_eq!(error.kind(), "cluster-not-whole", "{error}");
        assert!(error.to_string().contains(&address), "{error}");
    }
    assert_no_ledger(&target).await;
    let status = runner
        .status()
        .await
        .expect("a look needs no whole cluster");
    assert!(status.lock_holder().is_none());
}

#[tokio::test]
#[ignore = "needs a ClickHouse cluster"]
async fn a_cluster_must_be_named_on_a_server_that_is_part_of_one() {
    let target = target().await;
    let source = target.source(&[("0001_first.sql", table_on_cluster(&target, "first"))]);
    let refusal = RunError::ClusterNotNamed {
        clusters: vec![cluster_name(), cluster_with_no_server().0],
    };

    for server in servers() {
        let runner = housemartin::runner!(server, source.clone());
        let up = runner.up(UpCommand::All).await;
        assert_eq!(up, Err(refusal.clone()));
        assert_eq!(runner.status().await, Err(refusal.clone()));
        let with_an_empty_name = runner.with_cluster("").status().await;
        assert_eq!(with_an_empty_name, Err(refusal.clone()));
    }

    assert_eq!(refusal.kind(), "cluster-not-named");
    assert_no_ledger(&target).await;
}

#[tokio::test]
#[ignore = "needs a ClickHouse cluster"]
async fn a_ledger_that_was_made_the_other_way_is_refused() {
    let server: Client = servers().swap_remove(0);
    let source =
        |target: &Target| target.source(&[("0001_first.sql", table_on_cluster(target, "first"))]);
    let differs = |target: &Target, cluster: Option<String>, engine: &str| {
        Err(RunError::ClusterDiffers {
            database: target.ledger.clone(),
            cluster,
            engine: engine.into(),
        })
    };

    // No run can make this ledger here, so the test makes its table.
    let one_server = target().await;
    let ledger = &one_server.ledger;
    execute(&server, &format!("CREATE DATABASE {ledger}")).await;
    execute(
        &server,
        &format!("CREATE TABLE {ledger}.ledger (seq UInt64) ENGINE = MergeTree ORDER BY seq"),
    )
    .await;
    let up = runner_on(&server, source(&one_server))
        .up(UpCommand::All)
        .await;
    let message = message_of(&up);
    let way = format!(
        "so it was made on one server, and the cluster `{}` is named now; no command turns it \
         into the ledger of a cluster, so drop or rename that ledger's database on that server \
         and then, with the cluster named, record the applied migrations again with \
         `adopt --to <VERSION>` on the command line or `Runner::adopt` in a program; the rows of \
         the old ledger are not carried over",
        cluster_name()
    );
    assert!(message.ends_with(&way), "{message}");
    let kind = up.as_ref().err().map(RunError::kind);
    assert_eq!(kind, Some("cluster-differs"));
    assert_eq!(up, differs(&one_server, Some(cluster_name()), "MergeTree"));

    let of_a_cluster = target().await;
    runner_on(&server, source(&of_a_cluster))
        .up(UpCommand::All)
        .await
        .expect("the up with the cluster named succeeds");
    let up = housemartin::runner!(server, source(&of_a_cluster))
        .up(UpCommand::All)
        .await;
    let message = message_of(&up);
    let way = "so it was made with a cluster named, and none is named now; name the cluster with \
               `--cluster <NAME>` on the command line, the variable HOUSEMARTIN_CLUSTER or \
               `Runner::with_cluster` in a program";
    assert!(message.ends_with(way), "{message}");
    assert_eq!(up, differs(&of_a_cluster, None, "ReplicatedMergeTree"));
}
