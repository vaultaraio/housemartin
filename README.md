# housemartin

Schema migrations for ClickHouse, written in Rust: a library, a command-line tool, and a written format that other languages can implement.

> **Status: design stage.** Nothing here is usable yet. This repository holds the design while the first version is built. A release numbered 0.0.0 on crates.io is a placeholder that holds the name.

## What it is being built to do

- **Migrations as numbered SQL files.** Each file holds its up and its down, or says plainly that it cannot be undone.
- **A ledger that records every statement.** ClickHouse schema changes are not transactional, so a migration can stop partway. housemartin records each statement, so it can say exactly where a run stopped and continue from there.
- **Checksums.** An applied migration that was edited or removed is refused.
- **Strict order.** A gap in the versions, or a migration below one already applied, is refused.
- **A lock.** Two runs cannot migrate one target at the same time.
- **Single servers and clusters.** Both the Replicated database engine and `ON CLUSTER`.
- **Errors at compile time** when a Rust program builds its migrations in.
- **One command set**, as a standalone tool and inside your own program: `new`, `up`, `down`, `status`, `history`, `check` and more.
- **Checks before you run.** A drift check of the real schema against the migrations, and a check of the migrations against ClickHouse's best-practice rules.

It is not a ClickHouse client, a query builder or a tool for moving data. It has no template language: the SQL in a migration is the SQL that runs.

## Design

The reasons behind the design are in [docs/adr/](docs/adr/). The words the project uses are defined in [CONTEXT.md](CONTEXT.md).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). To report a security problem, see [SECURITY.md](SECURITY.md).

## Licence

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.

## Trademark

ClickHouse is a trademark of ClickHouse, Inc. housemartin is an independent project. It is not affiliated with or endorsed by ClickHouse, Inc.
