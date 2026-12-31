//! What the cluster holds on each server, and what it says of a server that does not answer.

use super::{Table, cluster_name, cluster_with_no_server, servers};

#[tokio::test]
#[ignore = "needs a ClickHouse cluster"]
async fn a_table_whose_path_names_no_shard_has_a_replica_on_every_server() {
    let servers = servers();
    let table = Table::new(&servers[0]).await;

    table
        .quorum_insert(&servers[0])
        .execute()
        .await
        .expect("all three replicas confirm the row");

    for server in &servers {
        let replicas: u64 = server
            .query_raw(&format!(
                "SELECT toUInt64(total_replicas) FROM system.replicas WHERE database = '{}'",
                table.database
            ))
            .fetch_one()
            .await
            .expect("each server holds a replica of the table");
        assert_eq!(replicas, 3);
    }
    assert_eq!(table.rows_on(&servers[1]).await, 1);
    assert_eq!(table.rows_on(&servers[2]).await, 1);
}

#[tokio::test]
#[ignore = "needs a ClickHouse cluster"]
async fn a_query_over_all_replicas_names_the_address_that_does_not_answer() {
    let server = &servers()[0];
    let count = |cluster: &str| {
        let sql = format!("SELECT count() FROM clusterAllReplicas('{cluster}', system.one)");
        server.query_raw(&sql).fetch_one::<u64>()
    };

    let up = count(&cluster_name()).await.expect("every server answers");
    assert_eq!(up, 3);

    let (cluster, address) = cluster_with_no_server();
    let error = count(&cluster)
        .await
        .expect_err("one address of this cluster does not answer")
        .to_string();
    assert!(error.contains("Code: 279"), "{error}");
    assert!(error.contains(&address), "{error}");
}
