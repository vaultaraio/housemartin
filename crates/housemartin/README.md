# housemartin

The housemartin library: the crate that Rust programs depend on. The command-line tool is a separate package, `housemartin-cli`, which installs a command named `housemartin`.

It reads the migrations from a folder, carries out an `up` or a `down` on one ClickHouse server, records a person's resolve of a statement and clears a stale lock, through the official client:

```rust
use housemartin::UpCommand;
use housemartin::clickhouse::Client;

let client = Client::default().with_url("http://localhost:8123");
let source = housemartin::read_folder("migrations")?;

let plan = housemartin::runner!(client, source)
    .up(UpCommand::All)
    .await?;
```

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
