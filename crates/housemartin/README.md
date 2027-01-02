# housemartin

The housemartin library: the crate that Rust programs depend on. The command-line tool is a separate package, `housemartin-cli`, which installs a command named `housemartin`.

It builds the migrations of a folder into a program, or reads them from the folder when the program runs, carries out an `up`, a `down`, an adopt or a rebuild on one ClickHouse server or on a named cluster, records a person's resolve of a statement, clears a stale lock, reads the status and history of a target and makes a dry run of an `up`, of a `down` or of an adopt, through the official client.

A whole program, with Tokio as its async runtime (the features `macros` and `rt-multi-thread` of `tokio`, checked with version 1.55.0 on 23 December 2026):

```rust
use std::process::ExitCode;

use housemartin::UpCommand;
use housemartin::clickhouse::Client;

#[tokio::main]
async fn main() -> ExitCode {
    if let Err(error) = migrate().await {
        eprintln!("{error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

async fn migrate() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::default().with_url("http://localhost:8123");
    let source = housemartin::read_folder("migrations")?;

    let plan = housemartin::runner!(client, source)
        .up(UpCommand::All)
        .await?;

    for migration in plan.migrations() {
        println!("applied {}", migration.name());
    }
    Ok(())
}
```

Its `main` prints the error's message and ends with a failure status, because a program that returns an error from `main` prints its debug form, and the message is the part that says what to do. (Checked with Rust 1.99.1 on 23 December 2026, in the source of its standard library.) `read_folder` returns a `FolderError` and `up` a `RunError`: call `kind()` on either, before `?` puts it in the `Box`, for the error's stable name, such as `locked`.

`source!` puts the migrations into the program itself: it reads the folder when the program is compiled, so the folder does not have to travel with the program, and an error of the source stops the compile. Two things change. The line that reads the folder becomes this one, with no `?`, because the expression is a `Source` and not a `Result`:

```rust
let source = housemartin::source!("migrations");
```

A new migration is a file that is added, and Cargo does not by itself compile a program again for an added file. So the package also gets the file `build.rs`, beside its manifest:

```rust
fn main() {
    println!("cargo::rerun-if-changed=migrations");
}
```

Without it, Cargo compiles the program again after the text of a file changes and after a file is removed, and not after a file is added, in the folder or in a new subfolder of it. With it, Cargo compiles the program again after each of the four. (Checked by compiling a program with Cargo 1.99.1 on 23 December 2026.)

`source!` takes a relative path from the folder of the package's manifest, and `read_folder` takes one from the folder that the program runs in. Stay with `read_folder` when the folder is chosen when the program runs.

To look at a target before you act, call `status`. It shows who holds the lock and lists every migration with its state (applied, pending or stopped partway) and with each reason that an `up` would be refused because of it. It only reads, and a lock that is held does not refuse it. Here `runner` is what `housemartin::runner!(client, source)` makes:

```rust
let status = runner.status().await?;

println!("ledger database: {}", status.ledger_database());
if let Some(holder) = status.lock_holder() {
    println!(
        "locked by user {} since {} UTC, build {}, label {}",
        holder.user, holder.since, holder.build, holder.label
    );
}
for migration in status.listing().migrations() {
    println!(
        "{} {} {}",
        migration.version().get(),
        migration.name(),
        migration.state().name()
    );
    for reason in migration.reasons() {
        println!("  an up would be refused: {reason}");
    }
}
```

To read every row of the ledger, call `history`. It returns the rows in sequence order, with the current database, the name of the ledger's database, the ledger revision when it is available and the holder of the lock. It only reads, and a lock that is held does not refuse it. The value holds statement text, stored downs and messages, which can hold secrets, so keep it private. The database user needs the grants of a status and `SELECT` on every column of the table `ledger`.

```rust
let history = runner.history().await?;

for entry in &history.rows {
    println!("{} {} {}", entry.at, entry.row.sequence_number, entry.row.kind);
}
```

To see what an `up` or a `down` would send before anything changes, call `dry_run_up` or `dry_run_down` with the same command. Each returns the plan, after the server has parsed every statement of it, and changes nothing; neither looks at the lock, so the command itself can still be refused with `locked`. For a database that already holds your tables, `adopt(version)` records the migrations up to that version as applied without running them, and `dry_run_adopt(version)` shows what it would record. On a target that is marked disposable, `rebuild()` reverts every applied migration, applies every migration again and returns both plans.

When a person will confirm a down, call `let prepared = runner.prepare_down(command).await?`, show the migrations and statements in `prepared.plan()`, and call `prepared.execute().await?` only after confirmation. The runner holds no lock while the person decides. Under the lock it checks the current database, the ledger table and its last sequence number, and the full plan. If any changed, `down-changed` means this run reverted nothing. Prepare the down again and ask for fresh confirmation. A direct `runner.down(command)` runs without confirmation.

After a down accepts its plan under the lock, `Runner::down` and `PreparedDown::execute` report a failure as `RunError::DownInterrupted`. Match its boxed `error` for the original cause. `kind()` still gives that cause’s kind. `reverted` lists the versions whose closing rows this run confirmed, `planned` counts the original migrations, and `version_to_keep` is the highest applied version the plan would leave, or 0 for none. A lost reply can hide a successful write or lock release. Check `Runner::status` and inspect the target. If every planned reversion was confirmed, the down is complete. Check the lock. If work remains, review a fresh plan with `DownCommand::To(version_to_keep)` against the original plan before confirming it.

A failed parse check sends no migration statement for execution. If the server refuses the final parse request with a nonzero error code, the error is `statement-not-parsed`. Check the SQL and the database user's limits, including `max_query_size`. A failed request without a code, including a missing reply, gives `request-failed`. Neither failure calls for a manual revert or `resolve`, including when previewing a stored down.

After a statement fails, `RunError::StatementFailed` holds `revision`, the ledger revision after its outcome row: once a person has checked the target, pass it to `runner.resolve(statement, resolution, revision).await?`. An error code of 0 means that no answer came and the statement may still be running. With `None`, or for any other error, review `runner.status().await?`. A lost reply can hide a confirmed outcome. Verify that the run and its queries have stopped and inspect the target. Record the reviewed statement and decision with `runner.resolve(statement, resolution, revision).await?`, passing the `LedgerRevision` from that same `Status::revision()`. With `None`, verify the ledger identity first. After `RunError::LedgerChanged`, inspect the new status and target again. Never refresh the revision on a previous decision.

A killed run can leave its lock. Only after a person verifies that the run and all its requests have stopped should the caller use `runner.unlock(&holder).await?`, with the `LockHolder` that was inspected, from `Runner::status` or `RunError::Locked`. Never clear a lock automatically.

Tests that run side by side on one server each need a ledger of their own, because one ledger has one lock. `with_ledger_database` gives a runner the name of its ledger's database, in place of the one that the source's settings name. In the example each test also has a database of its own for its tables, and the migrations name their tables without a database, so that a table is made in the database of the test's client (checked with ClickHouse 27.1.1.785 and version 0.15.3 of `clickhouse` on 23 December 2026).

```rust
use housemartin::UpCommand;
use housemartin::clickhouse::Client;

/// Gives one test a database and a ledger of its own, and applies the migrations there.
async fn migrated(test: &str) -> Result<Client, Box<dyn std::error::Error>> {
    let server = Client::default().with_url("http://localhost:8123");
    server
        .query(&format!("CREATE DATABASE IF NOT EXISTS {test}"))
        .execute()
        .await?;
    // A migration that names its tables without a database makes them in this one.
    let client = server.with_database(test);
    let source = housemartin::read_folder("migrations")?;
    housemartin::runner!(client.clone(), source)
        .with_ledger_database(format!("{test}_ledger"))?
        .up(UpCommand::All)
        .await?;
    Ok(client)
}

#[tokio::test]
async fn a_trade_is_stored() {
    let client = migrated("a_trade_is_stored")
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    // The test works on its own tables through `client`.
}

#[tokio::test]
async fn a_quote_is_stored() {
    let client = migrated("a_quote_is_stored")
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    // The test works on its own tables through `client`.
}
```

The name follows the rule of the setting `ledger_database`: the letters `A` to `Z` and `a` to `z`, digits and underscores, not empty, and no digit first. A ledger of its own is a lock of its own: two runs with different ledger databases are not kept apart, so give one only to runs that work on different data.

The example leaves the two databases of each test on the server. So on the next run the `up` has nothing to do, and the tables still hold the rows of the run before. A test that must start empty drops its two databases first, or takes new names.

With the feature `cli`, which is off by default, a program with a built-in source gets a command line from one line, its whole `main`:

```rust
fn main() -> std::process::ExitCode {
    housemartin::command_line!(housemartin::source!("migrations"))
}
```

Such a program has the commands `check`, which says whether the source is sound and needs no server, `status`, which shows what is applied, what is pending and who holds the lock, as text or with `--json` as one JSON object, `history`, which shows every row of the ledger in order, `up`, which applies the pending migrations, `down`, which reverts applied ones, `adopt --to <version>`, which records migrations as applied without running them, `rebuild`, which reverts and applies every migration again on a disposable target, `resolve`, which records whether a failed statement ran, `unlock`, which clears the lock that a dead run left, and `mark`, which marks the target as disposable or protected. `down` prints its plan and asks before it reverts, unless the target is marked disposable, and `adopt` lists what it would record and asks; with `--yes` each goes on with no question. `up`, `down` and `adopt` also take `--dry-run` and `--label <text>`, and `rebuild` takes `--label <text>`. `resolve` takes the statement as `--migration <version>`, `--section <up|down>` and `--statement <position>`, the ledger revision as `--at <UUID:LAST>`, what you found as `--ran` or `--not-run` and, if you like, a label for the row of the ledger as `--label <text>`. It sends no statement of a migration. `unlock` asks for confirmation or takes `--since "<time>"`. It also accepts `--label <text>`. `mark disposable` asks on every target, and `mark protected` asks nothing; both take `--yes` and `--label <text>`. From Rust, `runner.mark(Mark::Disposable)` sets the mark. A command that needs a server is told its server with `--url` (or `HOUSEMARTIN_URL`, else `http://localhost:8123`), `--user` (`HOUSEMARTIN_USER`), `--database` (`HOUSEMARTIN_DATABASE`) and, for a cluster, `--cluster` (`HOUSEMARTIN_CLUSTER`). A flag wins over its variable. An address whose query holds anything but a database is refused, because the command line sends no other part of a query to the server. The password comes from `HOUSEMARTIN_PASSWORD` or, with `--ask-password`, a hidden question. The feature brings TLS with the root certificates of the system for an `https://` address. The TLS library compiles C code, so the build uses the C compiler that the Rust toolchain needs to link. With the feature on, `Client::default()` of `clickhouse` 0.15.3 panics in the program's own code on a machine with no root certificate that can be used (checked on 23 December 2026). No test covers a run over HTTPS that succeeds, because the test server has no certificate; a test covers the error of a server that speaks no TLS, and one `status` over HTTPS that succeeded was made by hand on 23 December 2026, with ClickHouse 27.1.1.785, `rustls` 0.23.49 and a certificate named in `SSL_CERT_FILE`. The standalone tool `housemartin` is the same code with the source read from a folder, and it also has `new`, which writes the next migration file. On a cluster, `Runner::with_cluster` or `--cluster` keeps one ledger and one lock for all its servers; [the project's README](https://github.com/vaultaraio/housemartin#clusters) says what each server needs.

`up` and `down` print what the standalone tool prints. With one migration that creates a database and a table, on a server with no ledger yet, the tool printed:

```text
$ housemartin up --url http://localhost:8123
server: http://localhost:8123
applied 1 create_trades
applied 1 migration
```

When the server answers a statement with an error and the ledger revision is available, `up`, `down` and `rebuild` give the two `resolve` commands under the error: after a check of the target, run the one that fits, correct the statement if need be and run the command again. After a `rebuild` that stopped in an up, run `up` instead. After a lost reply, an unconfirmed outcome write or a lost lock with a statement in flight, and whenever a row followed the failure, run `status` with the same server, database and source. A lost reply can hide a successful write. Verify that the run and query have stopped, check the lock, and inspect what actually changed. A server error alone cannot tell you whether the statement ran.

```text
$ housemartin status --url http://localhost:8123
```

If a statement still waits, the ledger revision is available and status saw no lock, status offers both choices. For example, after verifying that statement 2 never ran, use the `--not-run` command from the reviewed status. Use `--ran` only after confirming the effects. Keep the same credentials and connection settings, including any environment variables. Here `$reviewed` holds the value you inspected.

```text
$ housemartin resolve --migration 1 --section up --statement 2 --at "$reviewed" --url http://localhost:8123 --not-run
server: http://localhost:8123
recorded statement 2 of the up of migration 1 as not run
the next up sends the statement again
```

Use the exact `--at` value from the review, shown as `ledger revision` or `revision` in `status --json`. It combines the table UUID and the last sequence number. An absent or unverifiable revision appears as `unavailable` or JSON `null`. Verify the ledger identity before proceeding. Any new row or a different ledger invalidates a copied command. On `ledger-changed`, inspect status and the target again. Never update `--at` automatically or retry an unconfirmed write.

For a deliberate repair of a finished statement or work already done on a stored down, verify the exact SQL and its effects and supply the revision from that review. A failed parse check alone calls for no resolution. `--label <text>` records a label with the decision.

Before using `housemartin unlock`, check `status`, and verify that the holder and its outstanding requests have stopped. Confirm the displayed lock with `yes`, or give a script `--since "<time>"` with the time that you saw. Never have a script fetch the time and clear a lock automatically. A status reader needs `SELECT` on `ledger` and `lock`.

**Not released yet: the 0.0.0 release is a placeholder** that holds the name and has no functionality.

housemartin is a tool for schema migrations on ClickHouse, written in Rust: a library, a command-line tool, and a written format that other languages can implement.

The design and the source are at <https://github.com/vaultaraio/housemartin>.

## License

Licensed under either of the Apache License, Version 2.0 or the MIT license, at your option.

## Trademark

ClickHouse is a trademark of ClickHouse, Inc. housemartin is an independent project. It is not affiliated with or endorsed by ClickHouse, Inc.
