//! A write that not every replica confirmed, and what sending it again does.

use super::{Table, servers};

#[tokio::test]
#[ignore = "needs a ClickHouse cluster"]
async fn a_quorum_write_that_lost_a_server_is_stored_once_when_it_is_sent_again() {
    let servers = servers();
    let table = Table::new(&servers[0]).await;
    let send = || {
        table
            .quorum_insert(&servers[0])
            .with_setting("insert_quorum_timeout", "2000")
            .with_setting("insert_deduplication_token", "one write")
            .execute()
    };

    table.stop_fetches(&servers[2]).await;
    let unknown = send()
        .await
        .expect_err("the third replica does not confirm the row")
        .to_string();
    assert!(unknown.contains("Code: 319"), "{unknown}");
    let refused = send()
        .await
        .expect_err("the quorum of the first send is still open")
        .to_string();
    assert!(refused.contains("Code: 286"), "{refused}");

    table.start_fetches(&servers[2]).await;
    // The next send is refused while the third replica does not have the row, so wait for it here.
    super::execute(&servers[2], &format!("SYSTEM SYNC REPLICA {}", table.name)).await;
    send().await.expect("the same write succeeds");

    for server in &servers {
        assert_eq!(table.rows_on(server).await, 1);
    }
}
