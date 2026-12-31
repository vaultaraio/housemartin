//! What a test needs of the cluster for the tests: its servers, the names of its two clusters, a
//! replicated table of its own and a way to make one server fall behind without stopping it.

mod quorum;
mod replicas;

use clickhouse::Client;
use clickhouse::query::Query;

use super::target::{send_by_hand, unique};

fn addresses() -> Vec<String> {
    let ports = required("CLICKHOUSE_CLUSTER_HTTP_PORTS");
    ports.split_whitespace().map(address).collect()
}

fn servers() -> Vec<Client> {
    let client = |address| {
        Client::default()
            .with_url(format!("http://{address}"))
            .with_user("default")
    };
    addresses().into_iter().map(client).collect()
}

fn cluster_name() -> String {
    required("CLICKHOUSE_CLUSTER_NAME")
}

/// The name of the second cluster, and the address in it where nothing listens.
fn cluster_with_no_server() -> (String, String) {
    let name = required("CLICKHOUSE_CLUSTER_NAME_WITH_NO_SERVER");
    let port = required("CLICKHOUSE_CLUSTER_NO_SERVER_PORT");
    (name, address(&port))
}

fn address(port: &str) -> String {
    format!("127.0.0.1:{port}")
}

fn required(variable: &str) -> String {
    std::env::var(variable).unwrap_or_else(|error| {
        panic!(
            "cannot read {variable}: {error}. `just test-all` sets it, and `just cluster-start` \
             starts the cluster"
        )
    })
}

async fn execute(server: &Client, sql: &str) {
    server
        .query_raw(sql)
        .execute()
        .await
        .unwrap_or_else(|error| panic!("the test cannot run {sql}: {error}"));
}

/// A table of one test, in a database of its own. The path of the table names no shard, so that each
/// server of the cluster holds a replica of it.
struct Table {
    database: String,
    name: String,
    /// This and the next field are kept for `drop`, which must not call anything that can panic.
    address: String,
    drop_database: String,
}

impl Table {
    async fn new(server: &Client) -> Self {
        let database = format!("hm_cluster_{}", unique());
        let cluster = cluster_name();
        // The guard is made first, so the database is also dropped when a request below fails.
        let table = Self {
            name: format!("{database}.rows"),
            address: addresses().swap_remove(0),
            drop_database: format!("DROP DATABASE IF EXISTS {database} ON CLUSTER {cluster} SYNC"),
            database,
        };
        let create = format!("CREATE DATABASE {} ON CLUSTER {cluster}", table.database);
        execute(server, &create).await;
        let create = format!(
            "CREATE TABLE {} ON CLUSTER {cluster} (id UInt32) ENGINE = \
             ReplicatedMergeTree('/clickhouse/hm_cluster/{{database}}/{{table}}', '{{replica}}') \
             ORDER BY id",
            table.name
        );
        execute(server, &create).await;
        table
    }

    /// An insert of one row that all three replicas must confirm.
    fn quorum_insert(&self, server: &Client) -> Query {
        server
            .query_raw(&format!("INSERT INTO {} VALUES (1)", self.name))
            .with_setting("async_insert", "0")
            .with_setting("insert_quorum", "3")
            .with_setting("insert_quorum_parallel", "0")
    }

    /// The rows that this server has, after every write that a quorum confirmed.
    async fn rows_on(&self, server: &Client) -> u64 {
        server
            .query_raw(&format!("SELECT count() FROM {}", self.name))
            .with_setting("select_sequential_consistency", "1")
            .fetch_one()
            .await
            .unwrap_or_else(|error| panic!("the test cannot read {}: {error}", self.name))
    }

    /// Makes this server miss the writes to the table, as a lost server would, while it still runs.
    async fn stop_fetches(&self, server: &Client) {
        execute(server, &format!("SYSTEM STOP FETCHES {}", self.name)).await;
    }

    async fn start_fetches(&self, server: &Client) {
        execute(server, &format!("SYSTEM START FETCHES {}", self.name)).await;
    }
}

impl Drop for Table {
    fn drop(&mut self) {
        // A database that stays behind must not fail a test.
        send_by_hand(&self.address, &self.drop_database).ok();
    }
}
