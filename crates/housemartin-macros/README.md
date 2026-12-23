# housemartin-macros

The macro that builds the migrations of housemartin into a program. A program does not depend on this crate: it depends on `housemartin` and writes `housemartin::source!("migrations")`. The macro reads the folder when the program is compiled, puts every file of it into the binary, and turns an error of reading the folder or of the source into a compile error.

**Not released yet: the 0.0.0 release is a placeholder** that holds the name and has no functionality.

housemartin is a tool for schema migrations on ClickHouse, written in Rust: a library, a command-line tool, and a written format that other languages can implement.

The design and the source are at <https://github.com/vaultaraio/housemartin>.

## License

Licensed under either of the Apache License, Version 2.0 or the MIT license, at your option.

## Trademark

ClickHouse is a trademark of ClickHouse, Inc. housemartin is an independent project. It is not affiliated with or endorsed by ClickHouse, Inc.
