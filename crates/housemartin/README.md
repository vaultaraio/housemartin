# housemartin

The housemartin library: the crate that Rust programs depend on. The command-line tool is a separate package, `housemartin-cli`, which installs a command named `housemartin`.

It reads the migrations from a folder, carries out an `up` or a `down` on one ClickHouse server, records a person's resolve of a statement, clears a stale lock and reads the status of a target, through the official client.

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

To look at a target before you act, call `status`. It shows what is applied, who holds the lock, and either the pending migrations or the reason an `up` would be refused. It only reads, and a lock that is held does not refuse it. Here `runner` is what `housemartin::runner!(client, source)` makes:

```rust
let status = runner.status().await?;

println!("ledger database: {}", status.ledger_database());
if let Some(holder) = status.lock_holder() {
    println!(
        "locked by user {} since {} UTC, build {}, label {}",
        holder.user, holder.since, holder.build, holder.label
    );
}
for (version, migration) in status.ledger().migrations() {
    if migration.applied().is_some() {
        println!("applied {} {}", version.get(), migration.name());
    }
}
match status.up_plan() {
    Ok(plan) => {
        for migration in plan.migrations() {
            println!("pending {} {}", migration.version().get(), migration.name());
        }
    }
    Err(refusal) => println!("an up would be refused: {refusal}"),
}
```

A statement that fails stops every later `up` and `down` on its target. A person checks the target and then says with `Runner::resolve` whether the statement ran.

A run that died can leave its lock, and every later run is then refused. A person makes sure that no run is alive and then clears the lock with `Runner::unlock`, which takes the four values that the error `locked` gives and records in the ledger that it cleared the lock.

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

The command line and clusters are not built yet.

**Not released yet: the 0.0.0 release is a placeholder** that holds the name and has no functionality.

housemartin is a tool for schema migrations on ClickHouse, written in Rust: a library, a command-line tool, and a written format that other languages can implement.

The design and the source are at <https://github.com/vaultaraio/housemartin>.

## License

Licensed under either of the Apache License, Version 2.0 or the MIT license, at your option.

## Trademark

ClickHouse is a trademark of ClickHouse, Inc. housemartin is an independent project. It is not affiliated with or endorsed by ClickHouse, Inc.
