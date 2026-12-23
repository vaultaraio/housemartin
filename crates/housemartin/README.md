# housemartin

The housemartin library: the crate that Rust programs depend on. The command-line tool is a separate package, `housemartin-cli`, which installs a command named `housemartin`.

It reads the migrations from a folder, carries out an `up` or a `down` on one ClickHouse server, records a person's resolve of a statement and clears a stale lock, through the official client.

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

A statement that fails stops every later `up` and `down` on its target. A person checks the target and then says with `Runner::resolve` whether the statement ran.

A run that died can leave its lock, and every later run is then refused. A person makes sure that no run is alive and then clears the lock with `Runner::unlock`, which takes the four values that the error `locked` gives and records in the ledger that it cleared the lock.

The command line, `status` and clusters are not built yet.

**Not released yet: the 0.0.0 release is a placeholder** that holds the name and has no functionality.

housemartin is a tool for schema migrations on ClickHouse, written in Rust: a library, a command-line tool, and a written format that other languages can implement.

The design and the source are at <https://github.com/vaultaraio/housemartin>.

## License

Licensed under either of the Apache License, Version 2.0 or the MIT license, at your option.

## Trademark

ClickHouse is a trademark of ClickHouse, Inc. housemartin is an independent project. It is not affiliated with or endorsed by ClickHouse, Inc.
