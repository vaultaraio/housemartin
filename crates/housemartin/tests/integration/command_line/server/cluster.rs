//! How a command line is told its cluster, what it prints of it and what a hint repeats of it.

use std::process::ExitCode;

use clickhouse::Client;
use housemartin::Source;

use crate::cluster::{
    addresses, cluster_name, cluster_with_no_server, execute, servers, table_on_cluster, target,
};
use crate::command_line::{Ran, environment, program_of, ran_as, run_apart};
use crate::target::{LOCK_BY_HAND, Target};

/// Runs a command of a program with `source` against the first server of the cluster.
async fn run(source: &Source, variable: Option<&str>, command: &str, options: &[&str]) -> Ran {
    let mut command_line = program_of(source.clone());
    if let Some(name) = variable {
        command_line = command_line.with_environment(environment(&[("HOUSEMARTIN_CLUSTER", name)]));
    }
    let url = format!("http://{}/", addresses()[0]);
    let arguments = [&[command, "--url", &url], options].concat();
    run_apart(command_line, &arguments).await
}

/// The text of a status of the one applied migration under a lock made by hand. `repeated` is what
/// the hint repeats after the address.
fn status_text(target: &Target, revision: &str, repeated: &str) -> String {
    let url = format!("http://{}/", addresses()[0]);
    format!(
        "server: {url}\n\
         cluster: {cluster}\n\
         ledger database: {ledger}\n\
         ledger revision: {revision}\n\
         lock: held by user `someone` since 2026-01-02 03:04:05.006 UTC, build `another 1.0`, \
         label `by hand`; `up`, `down` and `resolve` are refused while it is held\n\
         \x20 hint: check status and make sure the run and its queries have stopped. Only clear \
         the lock if it still matches:\n\
         \x20   housemartin unlock --since '2026-01-02 03:04:05.006' --url {url}{repeated}\n\
         migrations:\n\
         \x20 1  first  applied\n\
         an up has nothing to do\n",
        cluster = cluster_name(),
        ledger = target.ledger,
    )
}

#[tokio::test]
#[ignore = "needs a ClickHouse cluster"]
async fn a_cluster_is_named_by_a_flag_or_a_variable_and_is_shown_and_repeated() {
    let target = target().await;
    let source = target.source(&[("0001_first.sql", table_on_cluster(&target, "first"))]);
    let cluster = cluster_name();
    let dead = cluster_with_no_server().0;
    let url = format!("http://{}/", addresses()[0]);
    let named = ["--cluster", cluster.as_str()];
    let server: Client = servers().swap_remove(0);
    let ledger = &target.ledger;

    // With no ledger yet, so that the only reason to refuse is that no cluster is named.
    for unnamed in [
        run(&source, None, "status", &["--cluster", ""]).await,
        run(&source, Some(""), "status", &[]).await,
    ] {
        let message = format!(
            "error (cluster-not-named): no cluster is named, and the server is part of a cluster \
             with other servers (`{cluster}`, `{dead}`), so nothing was changed; name the cluster \
             with `--cluster <NAME>` on the command line, the variable HOUSEMARTIN_CLUSTER or \
             `Runner::with_cluster` in a program\n"
        );
        ran_as(&unnamed, ExitCode::FAILURE, "", &message);
    }
    // With the variable alone the run would be refused, so the flag wins.
    let up = run(&source, Some(&dead), "up", &named).await;
    let applied =
        format!("server: {url}\ncluster: {cluster}\napplied 1 first\napplied 1 migration\n");
    ran_as(&up, ExitCode::SUCCESS, &applied, "");
    let lock = format!(
        "CREATE TABLE {ledger}.lock ON CLUSTER {cluster} (held UInt8) ENGINE = Null \
         COMMENT '{LOCK_BY_HAND}'"
    );
    execute(&server, &lock).await;
    let runner = housemartin::runner!(server, source.clone()).with_cluster(&cluster);
    let history = runner.history().await.expect("the history of the ledger");
    let revision = history.revision.as_ref().expect("a revision").to_string();

    let typed = run(&source, Some(&dead), "status", &named).await;
    let repeated = format!(" --cluster {cluster}");
    let text = status_text(&target, &revision, &repeated);
    ran_as(&typed, ExitCode::SUCCESS, &text, "");
    let of_variable = run(&source, Some(&cluster), "status", &[]).await;
    let text = status_text(&target, &revision, "");
    ran_as(&of_variable, ExitCode::SUCCESS, &text, "");

    let shown = format!(r#""server":{{"url":"{url}","database":null,"cluster":"{cluster}"}}"#);
    let json = run(&source, None, "status", &["--cluster", &cluster, "--json"]).await;
    let expected = format!(
        r#"{{{shown},"ledger_database":"{ledger}","revision":"{revision}","lock":{LOCK_BY_HAND},"disposable":false,"migrations":[{{"version":1,"name":"first","file":"0001_first.sql","state":"applied","reasons":[],"ahead":false}}],"up":{{"outcome":"nothing-to-do"}}}}
"#
    );
    ran_as(&json, ExitCode::SUCCESS, &expected, "");

    let text = run(&source, None, "history", &named).await;
    let rows = history.rows.iter();
    let [at_1, at_2, at_3] =
        <[&str; 3]>::try_from(rows.map(|row| row.at.as_str()).collect::<Vec<_>>())
            .expect("three rows");
    let elapsed = history.rows[1].elapsed_ms;
    let checksum = &history.rows[2].row.checksum;
    let build = &history.rows[0].build;
    let by = format!(r#"user="default" build={build:?} label="""#);
    let expected = format!(
        "server: {url:?}\n\
         cluster: {cluster:?}\n\
         current database: \"default\"\n\
         ledger database: {ledger:?}\n\
         ledger revision: {revision}\n\
         lock: user \"someone\" since \"2026-01-02 03:04:05.006\" UTC, build \"another 1.0\", label \"by hand\"\n\
         Lock and rows are read separately. A request may still be running. Check status and the target before resolving.\n\
         seq=1 {at_1:?} UTC started format=1 {by} version=1 name=\"first\" section=\"up\" position=1 query_id=\"{ledger}-1\"\n\
         seq=2 {at_2:?} UTC finished format=1 {by} version=1 name=\"first\" section=\"up\" position=1 elapsed_ms={elapsed}\n\
         seq=3 {at_3:?} UTC applied format=1 {by} version=1 name=\"first\" checksum={checksum:?}\n"
    );
    ran_as(&text, ExitCode::SUCCESS, &expected, "");
    let json = run(&source, Some(&cluster), "history", &["--json"]).await;
    assert!(json.out.starts_with(&format!("{{{shown},")), "{}", json.out);
}
