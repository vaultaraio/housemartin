//! An `up` against a real server: what it creates, what it records and what it sends.

use std::io;
use std::net::{TcpListener, TcpStream};

use housemartin::{ListedState, RunError, UpCommand, Version};

use super::failure::{one_table, refuse_rows_of_kind, store_row_of_another_writer};
use crate::stored_row::StoredRow;
use crate::target::{Target, macro_build};

fn column(
    name: &str,
    kind: &str,
    default_kind: &str,
    default: &str,
) -> (String, String, String, String) {
    (
        name.into(),
        kind.into(),
        default_kind.into(),
        default.into(),
    )
}

/// The engine of the ledger's table with its settings, as the server holds it.
async fn engine_of_the_ledger(target: &Target) -> String {
    target
        .value(&format!(
            "SELECT engine_full FROM system.tables WHERE database = '{}' AND name = 'ledger'",
            target.ledger
        ))
        .await
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_first_up_creates_the_ledger_as_the_format_defines_it() {
    let target = Target::new().await;

    let plan = housemartin::runner!(target.client.clone(), target.source(&[]))
        .up(UpCommand::All)
        .await
        .expect("an up with nothing to do succeeds");

    assert!(plan.migrations().is_empty());
    let columns: Vec<(String, String, String, String)> = target
        .client
        .query(
            "SELECT name, type, default_kind, default_expression FROM system.columns \
             WHERE database = ? AND table = 'ledger' ORDER BY position",
        )
        .bind(&target.ledger)
        .fetch_all()
        .await
        .expect("the server lists the columns");
    let plain = |name, kind| column(name, kind, "", "");
    assert_eq!(
        columns,
        [
            plain("seq", "UInt64"),
            column("at", "DateTime64(3, 'UTC')", "DEFAULT", "now64(3)"),
            plain("kind", "LowCardinality(String)"),
            plain("format", "UInt16"),
            plain("version", "UInt64"),
            plain("name", "String"),
            plain("section", "LowCardinality(String)"),
            plain("position", "UInt32"),
            plain("text", "String"),
            plain("checksum", "String"),
            plain("down", "Array(String)"),
            plain("ran", "Bool"),
            plain("error_code", "UInt32"),
            plain("message", "String"),
            plain("elapsed_ms", "UInt32"),
            column("user", "LowCardinality(String)", "DEFAULT", "currentUser()"),
            plain("build", "LowCardinality(String)"),
            plain("label", "String"),
        ]
    );
    let table: (String, String, String) = target
        .client
        .query(
            "SELECT engine, sorting_key, partition_key FROM system.tables \
             WHERE database = ? AND name = 'ledger'",
        )
        .bind(&target.ledger)
        .fetch_one()
        .await
        .expect("the server describes the ledger");
    assert_eq!(table, ("MergeTree".into(), "seq".into(), String::new()));
    let engine = engine_of_the_ledger(&target).await;
    assert!(
        engine.contains("non_replicated_deduplication_window = 10000"),
        "{engine}"
    );
    assert!(!target.has_lock().await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn the_server_keeps_the_first_row_for_a_sequence_number() {
    let target = Target::new().await;
    let (_, files) = one_table(&target);
    // These settings of the caller turn deduplication off unless the insert turns it on again.
    let client = target
        .client
        .clone()
        .with_setting("deduplicate_insert", "backward_compatible_choice")
        .with_setting("insert_deduplicate", "0");
    housemartin::runner!(client, target.source(&files))
        .up(UpCommand::All)
        .await
        .expect("the up succeeds");
    let written = target.rows().await;
    assert_eq!(target.kinds().await, ["started", "finished", "applied"]);

    for row in &written {
        store_row_of_another_writer(&target, row.seq).await;
    }

    assert_eq!(target.rows().await, written);
}

/// Runs an up of these files through a relay that loses the answers to the first `lose` sends of
/// the row `started`. Returns how often that row was sent.
async fn up_that_loses_answers(
    target: &Target,
    files: &[(&str, String)],
    lose: usize,
) -> (Result<(), RunError>, usize) {
    let listener = TcpListener::bind("127.0.0.1:0")
        .unwrap_or_else(|error| panic!("the relay needs a free port: {error}"));
    let address = listener
        .local_addr()
        .unwrap_or_else(|error| panic!("the relay has an address: {error}"));
    let relay = std::thread::spawn(move || -> io::Result<usize> {
        let mut sends = 0;
        crate::relay::serve(listener, crate::server::address(), |body, reply| {
            if let Some(reply) = reply
                && String::from_utf8_lossy(body).contains("started")
            {
                sends += 1;
                if sends <= lose {
                    reply.clear();
                }
            }
            Ok(())
        })?;
        Ok(sends)
    });
    let client = target
        .client
        .clone()
        .with_url(format!("http://{address}"))
        .with_header("Connection", "close");
    let result = housemartin::runner!(client, target.source(files))
        .up(UpCommand::All)
        .await
        .map(|_| ());
    drop(
        TcpStream::connect(address)
            .unwrap_or_else(|error| panic!("an empty connection ends the relay: {error}")),
    );
    let sends = relay
        .join()
        .unwrap_or_else(|error| panic!("the relay ran: {error:?}"))
        .unwrap_or_else(|error| panic!("requests reached the server: {error}"));
    (result, sends)
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_ledger_insert_with_no_answer_is_sent_again_and_one_with_an_error_code_is_not() {
    for (lose, expected_sends) in [(1, 2), (3, 3)] {
        let target = Target::new().await;
        let data = &target.data;
        target
            .execute(&format!(
                "CREATE TABLE {data}.t (x UInt64) ENGINE = MergeTree ORDER BY x"
            ))
            .await;
        let files = [(
            "0001_first.sql",
            format!("INSERT INTO {data}.t SELECT 1;\n-- housemartin:irreversible\n"),
        )];

        let (result, sends) = up_that_loses_answers(&target, &files, lose).await;

        result.expect("the up goes on to its end");
        assert_eq!(sends, expected_sends);
        assert_eq!(target.kinds().await, ["started", "finished", "applied"]);
        let count = format!("SELECT count() FROM {data}.t");
        assert_eq!(target.value::<u64>(&count).await, 1);
    }

    let target = Target::new().await;
    let (_, files) = one_table(&target);
    refuse_rows_of_kind(&target, "started").await;

    let (result, sends) = up_that_loses_answers(&target, &files, 0).await;

    let Err(RunError::RequestFailed { error, .. }) = result else {
        panic!("expected a failed request, got {result:?}");
    };
    assert_eq!((error.error_code, sends), (469, 1));
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_ledger_made_with_no_window_keeps_working() {
    let target = Target::new().await;
    target.up(&[]).await;
    target
        .execute(&format!(
            "ALTER TABLE {}.ledger RESET SETTING non_replicated_deduplication_window",
            target.ledger
        ))
        .await;
    let window = "non_replicated_deduplication_window";
    assert!(!engine_of_the_ledger(&target).await.contains(window));

    let (_, files) = one_table(&target);
    target.up(&files).await;

    assert_eq!(target.kinds().await, ["started", "finished", "applied"]);
    let runner = housemartin::runner!(target.client.clone(), target.source(&files));
    let status = runner.status().await.expect("the ledger can be read");
    assert_eq!(
        status.listing().migrations()[0].state(),
        ListedState::Applied
    );
    assert!(!engine_of_the_ledger(&target).await.contains(window));
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn an_up_records_every_row_and_a_second_up_has_nothing_to_do() {
    let target = Target::new().await;
    let data = &target.data;
    let create = format!("CREATE TABLE {data}.trades (id UInt64) ENGINE = MergeTree ORDER BY id");
    let alter = format!("ALTER TABLE {data}.trades ADD COLUMN note String");
    let drop = format!("DROP TABLE {data}.trades");
    let quotes = format!("CREATE TABLE {data}.quotes (id UInt64) ENGINE = MergeTree ORDER BY id");
    let source = target.source(&[
        (
            "0001_create_trades.sql",
            format!("{create};\n{alter};\n-- housemartin:down\n{drop};\n"),
        ),
        (
            "0002_create_quotes.sql",
            format!("{quotes};\n-- housemartin:irreversible\n"),
        ),
    ]);
    let checksums: Vec<String> = source
        .migrations()
        .iter()
        .map(|migration| migration.checksum().to_string())
        .collect();
    let runner = housemartin::runner!(target.client.clone(), source);

    let plan = runner.up(UpCommand::All).await.expect("the up succeeds");

    let run = target.written_by(macro_build(), "").await;
    let statement = |seq, kind, version, name: &str, position, text: &str| {
        run.row(seq, kind, version, name)
            .statement("up", position, text)
    };
    let applied = |seq, version: u64, name: &str, down: Vec<String>| StoredRow {
        checksum: checksums[usize::from(version != 1)].clone(),
        down,
        ..run.row(seq, "applied", version, name)
    };
    let expected = [
        statement(1, "started", 1, "create_trades", 1, &create),
        statement(2, "finished", 1, "create_trades", 1, ""),
        statement(3, "started", 1, "create_trades", 2, &alter),
        statement(4, "finished", 1, "create_trades", 2, ""),
        applied(5, 1, "create_trades", vec![drop.clone()]),
        statement(6, "started", 2, "create_quotes", 1, &quotes),
        statement(7, "finished", 2, "create_quotes", 1, ""),
        applied(8, 2, "create_quotes", Vec::new()),
    ];
    assert_eq!(target.rows_without_times().await, expected);
    assert!(target.has_table(data, "trades").await && target.has_table(data, "quotes").await);
    let state = target.state().await;
    assert!(
        state
            .migrations()
            .values()
            .all(|state| state.applied().is_some())
    );
    assert_eq!(state.migrations().len(), 2);
    let planned: Vec<u64> = plan
        .migrations()
        .iter()
        .map(|migration| migration.version().get())
        .collect();
    assert_eq!(planned, [1, 2]);
    assert!(!target.has_lock().await);

    let second = runner
        .up(UpCommand::All)
        .await
        .expect("nothing to do is a success");

    assert!(second.migrations().is_empty());
    assert_eq!(second.ahead(), [] as [Version; 0]);
    assert_eq!(target.rows_without_times().await, expected);
    assert!(!target.has_lock().await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_cached_ledger_cannot_repeat_an_insert() {
    let target = Target::new().await;
    let (_, [create]) = one_table(&target);
    let insert = format!(
        "INSERT INTO {}.t SELECT 1;\n-- housemartin:irreversible\n",
        target.data
    );
    let files = [create, ("0002_insert.sql", insert)];
    target.up(&files[..1]).await;

    let caller = target.client_with_query_cache();
    let count = format!("SELECT count() FROM {}.t", target.data);
    let cached_count = || caller.query_raw(&count).fetch_one::<u64>();
    assert_eq!(cached_count().await.expect("the table exists"), 0);
    let runner = housemartin::runner!(caller.clone(), target.source(&files));
    let before = runner.status().await.expect("status before the insert");
    assert_eq!(
        before.listing().migrations()[1].state(),
        ListedState::Pending
    );

    let applied = runner
        .up(UpCommand::All)
        .await
        .expect("the insert succeeds");
    let after = runner.status().await.expect("status after the insert");
    let repeat = runner
        .up(UpCommand::All)
        .await
        .expect("the next up succeeds");

    assert_eq!(target.value::<u64>(&count).await, 1);
    assert_eq!(cached_count().await.expect("the caller still caches"), 0);
    assert_eq!(before.up_plan(), Ok(&applied));
    assert_eq!(
        after.listing().migrations()[1].state(),
        ListedState::Applied
    );
    assert!(repeat.migrations().is_empty());
    assert_eq!(after.up_plan(), Ok(&repeat));
    let sequences: Vec<_> = target.rows().await.iter().map(|row| row.seq).collect();
    assert_eq!(sequences, [1, 2, 3, 4, 5, 6]);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_statement_reaches_the_server_byte_for_byte() {
    let target = Target::new().await;
    let create = "CREATE TABLE q (a String, b String, c String) ENGINE = MergeTree ORDER BY a";
    let insert = "INSERT INTO q SELECT 'what?', '??', 1 ? 'yes' : 'no'";
    let source = target.source(&[(
        "0001_q.sql",
        format!("{create};\n{insert};\n-- housemartin:irreversible\n"),
    )]);
    // The tables are named without a database, so they land in the database of the caller's client.
    let client = target.client.clone().with_database(&target.data);

    housemartin::runner!(client, source)
        .up(UpCommand::All)
        .await
        .expect("the up succeeds");

    let stored: (String, String, String) = target
        .value(&format!("SELECT a, b, c FROM {}.q", target.data))
        .await;
    assert_eq!(stored, ("what?".into(), "??".into(), "yes".into()));
    let rows = target.rows().await;
    assert_eq!(rows[2].text, insert);
    assert!(!target.has_lock().await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_running_statement_has_its_query_id_and_the_request_settings() {
    let target = Target::new().await;
    let source = target.source(&[(
        "0001_slow.sql",
        String::from("SELECT 1;\nSELECT sleep(1);\n-- housemartin:irreversible\n"),
    )]);
    // This client asks the server to keep an inserted row in memory for a minute and not to wait
    // for it. So a row is in the ledger at once only if the run writes it with `async_insert=0`.
    let client = target
        .client
        .clone()
        .with_setting("async_insert", "1")
        .with_setting("wait_for_async_insert", "0")
        .with_setting("async_insert_use_adaptive_busy_timeout", "0")
        .with_setting("async_insert_busy_timeout_max_ms", "60000");
    let runner = housemartin::runner!(client, source);

    let running = tokio::spawn(async move { runner.up(UpCommand::All).await });
    let query_id = format!("{}-3", target.ledger);
    let listed = format!("SELECT count() FROM system.processes WHERE query_id = '{query_id}'");
    target.wait_for(&running, &listed).await;
    let request: (String, String, String, String, u8, u8) = target
        .value(&format!(
            "SELECT query, Settings['http_wait_end_of_query'], Settings['mutations_sync'], \
             Settings['async_insert'], mapContains(Settings, 'max_query_size'), \
             mapContains(Settings, 'distributed_ddl_task_timeout') \
             FROM system.processes WHERE query_id = '{query_id}'"
        ))
        .await;
    let rows = target.rows().await;
    running
        .await
        .expect("the run does not panic")
        .expect("the up succeeds");

    let as_sent = (
        "SELECT sleep(1)".into(),
        "1".into(),
        "2".into(),
        "0".into(),
        0,
        0,
    );
    assert_eq!(request, as_sent);
    let last = rows.last().expect("the ledger has rows");
    assert_eq!((last.seq, last.kind.as_str()), (3, "started"));
    let finished = &target.rows().await[3];
    assert_eq!((finished.seq, finished.kind.as_str()), (4, "finished"));
    assert!(finished.elapsed_ms >= 1000, "{}", finished.elapsed_ms);
    assert!(!target.has_lock().await);
}
