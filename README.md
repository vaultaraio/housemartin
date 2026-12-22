# housemartin

Schema migrations for ClickHouse, written in Rust: a library, a command-line tool, and a written format that other languages can implement.

> **Status: design stage.** Nothing here is usable yet. This repository holds the design while the first version is built. A release numbered 0.0.0 on crates.io is a placeholder that holds the name.

## What it is being built to do

- **Migrations as numbered SQL files.** Each file holds its up and its down, or says plainly that it cannot be undone.
- **A ledger that records every statement.** ClickHouse schema changes are not transactional, so a migration can stop partway. housemartin records each statement, so it can say exactly where a run stopped and continue from there.
- **Checksums.** An applied migration whose file was edited is refused, and so is one whose file is gone while the source holds a later one.
- **Strict order.** A gap in the versions is refused, unless the source uses timestamp numbering. A migration below one already applied is refused.
- **A lock.** Two runs cannot migrate one target at the same time.
- **Single servers and clusters.** Both the Replicated database engine and `ON CLUSTER`.
- **Errors at compile time** when a Rust program builds its migrations in.
- **One command set**, as a standalone tool and inside your own program: `new`, `up`, `down`, `status`, `history`, `check` and more.
- **Checks before you run.** A drift check of the real schema against the migrations, and a check of the migrations against ClickHouse's best-practice rules.

It is not a ClickHouse client, a query builder or a tool for moving data. It has no template language: the SQL in a migration is the SQL that runs.

## Using it

There is nothing to use yet. The project's crates are on crates.io as `housemartin`, `housemartin-core`, `housemartin-macros` and `housemartin-cli`. Each is at version 0.0.0, a placeholder with no functionality. The full install steps and a first example go here when the first working version is released.

Two names are worth knowing now, because they differ:

- The command you type is `housemartin`, for example `housemartin up` or `housemartin status`.
- The package that installs that command is `housemartin-cli`. You name it once, in `cargo install housemartin-cli`. The package `housemartin` is the library that Rust programs depend on.

## Working on it

You need three things: a current stable Rust toolchain, [just](https://github.com/casey/just) and [pre-commit](https://pre-commit.com).

```sh
just setup    # install the git hooks, once after you clone
just check    # run the checks to pass before you open a pull request
just          # list the other recipes
```

CI runs `just ci` on every pull request. That adds a secret scan of the history, a dependency audit, mutation tests, a check of line coverage and the tests that need a real ClickHouse server. CI installs the tools for those and starts a server, so you do not have to. To run `just ci` yourself you need the tools and a server.

| Path | Holds |
| --- | --- |
| `crates/housemartin` | The library that programs depend on |
| `crates/housemartin-core` | The rules, with no input or output |
| `crates/housemartin-macros` | Compile-time support for building migrations into a binary |
| `crates/housemartin-cli` | The standalone `housemartin` binary |
| `docs/adr/` | One short record for each design decision |
| `docs/format.md` | The format of a source, of the ledger and of a plan, which every implementation follows |
| `conformance/` | Test cases written as data, for every implementation |
| `CONTEXT.md` | The words the project uses, with one meaning each |
| `justfile` | The everyday commands |

`housemartin-core` reads a source and its settings, and gives each migration its checksum, the statements of its up and either the statements of its down or the mark that it is irreversible. It also reads the rows of a ledger, given to it as data, and works out the state of each statement and migration. From a source, that state and a command, it makes the plan of an up or of a down: the statements to send, in order, and the row that closes each migration, or one error. Nothing is sent yet, and nothing creates or reads the ledger's table on a server. The other three crates are placeholders today.

## Design

The reasons behind the design are in [docs/adr/](docs/adr/). The format of a source, of the ledger and of a plan is in [docs/format.md](docs/format.md), a draft that may change until the first release. The words the project uses are defined in [CONTEXT.md](CONTEXT.md).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). To report a security problem, see [SECURITY.md](SECURITY.md).

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.

## Trademark

ClickHouse is a trademark of ClickHouse, Inc. housemartin is an independent project. It is not affiliated with or endorsed by ClickHouse, Inc.
