# 0011 Four crates

Accepted December 19, 2026.

## Context
Three needs pull the code apart. A port to another language wraps the rules without a network stack (record 0002). Building a source into a binary, with errors at compile time, needs a procedural macro, and Rust requires such a macro to live in a crate of its own. A library must not make every user compile a command-line parser (record 0009).

## Decision
The project is a workspace of four crates:
- `housemartin-core`: the rules, with no input or output.
- `housemartin-macros`: builds a source into a binary and reports its errors at compile time.
- `housemartin`: the library that programs depend on. It holds the runner and re-exports the core and the macro.
- `housemartin-cli`: the standalone binary, named `housemartin`.

## Consequences
- The standalone tool is installed with `cargo install housemartin-cli`.
- The macro and the runner apply the same rules, because both call the core.
- The command-line code lives in the library behind an optional feature. `housemartin-cli` turns it on and adds only a `main`.
