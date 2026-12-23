# 0055 `source!` builds a source into the binary

Accepted 23 December 2026.

## Context
A program that reads its migrations when it runs must carry their folder, and finds a bad file only then. Record 0011 gives the job of building them in to `housemartin-macros`, and record 0028 gives the macro the same input as the tool.

## Decision
- `housemartin::source!("migrations")` is an expression of type `Source`, not a `Result`: the core checks the files when the program is compiled.
- A program calls a `macro_rules!` macro of the library. It hands `$crate` to the procedural macro, which the library re-exports only as a hidden item. So a program that renames the dependency is served.
- The macro crate walks the folder with code of its own. A test of the library compares a built-in source with the one that `read_folder` reads, which keeps the two walks in agreement.
- Every file goes into the binary, and the library reads them again with the same core when the expression runs. An exact version requirement keeps the macro crate and the library of one release.
- A relative path is taken from the folder of the package's manifest.

## Consequences
- On stable Rust a procedural macro cannot say that it read a folder: `proc_macro::tracked::path` is unstable (rust-lang/rust#99515, checked with rustc 1.99.1 on 23 December 2026). The expansion names each file with `include_bytes!`, so Cargo 1.99.1 compiles again after a file changes or is removed, and after a file is added only with a build script that watches the folder (checked on 23 December 2026).
- A rule of reading a folder is changed in two places.
