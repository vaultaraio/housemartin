//! A write of a row of the ledger that lost a server or lost its answer.

use std::io;
use std::net::{TcpListener, TcpStream};

use housemartin::{PlanError, Resolution, RunError, Section, StatementToResolve, UpCommand};

use super::{
    addresses, cluster_name, count_on, execute, rows_on, runner_on, servers, table_on_cluster,
    target,
};
use crate::target::revision_of;

#[tokio::test]
#[ignore = "needs a ClickHouse cluster"]
async fn a_ledger_write_that_lost_a_server_is_sent_again_and_stored_once() {
    let servers = servers();
    let target = target().await;
    let mut files = vec![("0001_first.sql", table_on_cluster(&target, "first"))];
    runner_on(&servers[0], target.source(&files))
        .up(UpCommand::All)
        .await
        .expect("the first up succeeds");
    let ledger = format!("{}.ledger", target.ledger);
    execute(&servers[2], &format!("SYSTEM STOP FETCHES {ledger}")).await;
    files.push(("0002_second.sql", table_on_cluster(&target, "second")));
    let source = target.source(&files);
    let impatient = servers[0]
        .clone()
        .with_setting("insert_quorum_timeout", "2000");

    let error = runner_on(&impatient, source.clone())
        .up(UpCommand::All)
        .await
        .expect_err("the third server does not confirm the row");
    // The row is on two servers, and a read of the runner does not show it yet.
    let open = runner_on(&servers[0], source.clone()).status().await;
    execute(&servers[2], &format!("SYSTEM START FETCHES {ledger}")).await;
    execute(&servers[2], &format!("SYSTEM SYNC REPLICA {ledger}")).await;

    // The second send finds the quorum of the first still open. The first alone would give 319.
    let code = match &error {
        RunError::RequestFailed { error, .. } => Some(error.error_code),
        _ => None,
    };
    assert_eq!(code, Some(286), "{error}");
    let open = open.expect("a status while the quorum is open");
    assert!(open.up_plan().is_ok(), "{:?}", open.up_plan());
    let tables = format!(
        "SELECT count() FROM system.tables WHERE database = '{}' AND name = 'second'",
        target.data
    );
    let rows = rows_on(&servers[0], &target).await;
    for server in &servers {
        assert_eq!(count_on(server, &tables).await, 0);
        assert_eq!(rows_on(server, &target).await, rows);
    }
    let numbers: Vec<u64> = rows.iter().map(|row| row.seq).collect();
    assert_eq!(numbers, [1, 2, 3, 4]);

    let another = runner_on(&servers[1], source.clone());
    let waiting = PlanError::StatementWaitingForAPerson {
        version: 2,
        section: Section::Up,
        position: 1,
    };
    let status = another.status().await.expect("status reads the ledger");
    assert_eq!(status.up_plan(), Err(&waiting));
    let statement = StatementToResolve {
        version: 2,
        section: Section::Up,
        position: 1,
    };
    another
        .resolve(statement, Resolution::NotRun, revision_of(&another).await)
        .await
        .expect("the resolve is recorded");
    let applied = runner_on(&servers[0], source)
        .up(UpCommand::All)
        .await
        .expect("the next up applies the migration");
    assert_eq!(applied.migrations().len(), 1);
}

#[tokio::test]
#[ignore = "needs a ClickHouse cluster"]
async fn a_ledger_write_on_a_cluster_whose_answer_is_lost_is_sent_again() {
    let servers = servers();
    let target = target().await;
    let source = target.source(&[("0001_first.sql", table_on_cluster(&target, "first"))]);
    let listener = TcpListener::bind("127.0.0.1:0").expect("the relay needs a free port");
    let relay_address = listener.local_addr().expect("the relay has an address");
    let server_address = addresses().swap_remove(0);
    let relay = std::thread::spawn(move || -> io::Result<usize> {
        let mut sends = 0;
        crate::relay::serve(listener, server_address, |body, reply| {
            if let Some(reply) = reply
                && String::from_utf8_lossy(body).contains("started")
            {
                sends += 1;
                if sends == 1 {
                    reply.clear();
                }
            }
            Ok(())
        })?;
        Ok(sends)
    });
    let client = servers[0]
        .clone()
        .with_url(format!("http://{relay_address}"))
        .with_header("Connection", "close");

    let outcome = housemartin::runner!(client, source)
        .with_cluster(cluster_name())
        .up(UpCommand::All)
        .await;

    drop(TcpStream::connect(relay_address).expect("an empty connection ends the relay"));
    let sends = relay
        .join()
        .expect("the relay ran")
        .expect("requests reached the server");
    outcome.expect("the up goes on to its end");
    assert_eq!(sends, 2);
    for server in &servers {
        let rows = rows_on(server, &target).await;
        let kinds: Vec<&str> = rows.iter().map(|row| row.kind.as_str()).collect();
        assert_eq!(kinds, ["started", "finished", "applied"]);
    }
}
