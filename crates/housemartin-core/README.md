# housemartin-core

The rules of housemartin, with no input or output. This crate reads a source and its settings: it takes the names and the bytes of the files of a migration folder, and returns the settings and the migrations in version order, or a typed error. Each migration has its checksum, the statements of its up, and either the statements of its down or the mark that it is irreversible. It also reads a ledger: it takes the rows as data and returns what they say about the target and about each migration and its statements, or a typed error. From a source, that state and a command, it makes the plan of an up, of a down or of an adopt, or the two plans of a rebuild, or a typed error: the statements to send, in order, and the row that closes each migration. It also lists every migration of a source and a ledger with its state. It also says whether a person may resolve a statement of a ledger. It sends nothing. The rules are in the format document at <https://github.com/vaultaraio/housemartin/blob/main/docs/format.md>.

**This crate is not released yet.** The release numbered 0.0.0 is a placeholder that holds the name while the first version of housemartin is built. Do not depend on it yet.

housemartin is a tool for schema migrations on ClickHouse, written in Rust: a library, a command-line tool, and a written format that other languages can implement.

The design and the source are at <https://github.com/vaultaraio/housemartin>.

## License

Licensed under either of the Apache License, Version 2.0 or the MIT license, at your option.

## Trademark

ClickHouse is a trademark of ClickHouse, Inc. housemartin is an independent project. It is not affiliated with or endorsed by ClickHouse, Inc.
