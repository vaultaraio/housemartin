# housemartin-cli

The housemartin command-line tool. This package installs a command named `housemartin`.

It has two commands so far, and neither needs a server: `new "<name>"` writes the next migration file into the source folder, and `check` says whether the source is sound. The source folder is `migrations` in the folder that the tool runs in, or the one that `--source <folder>` names.

Build it from the repository with `cargo build -p housemartin-cli`, which makes `target/debug/housemartin`.

**The 0.0.0 release on crates.io is a placeholder.** It holds the name while the first version of housemartin is built, and it has no functionality. Do not depend on it yet.

housemartin is a tool for schema migrations on ClickHouse, written in Rust: a library, a command-line tool, and a written format that other languages can implement.

The design and the source are at <https://github.com/vaultaraio/housemartin>.

## License

Licensed under either of the Apache License, Version 2.0 or the MIT license, at your option.

## Trademark

ClickHouse is a trademark of ClickHouse, Inc. housemartin is an independent project. It is not affiliated with or endorsed by ClickHouse, Inc.
