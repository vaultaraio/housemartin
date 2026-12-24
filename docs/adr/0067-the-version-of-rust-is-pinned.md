# 0067 The version of Rust is pinned in the repository

Accepted 24 December 2026.

## Context
CI built with the stable Rust of its runner image, and a contributor with the Rust of their machine. On 23 December 2026 the runner had Rust 1.100.0 and a contributor's machine had 1.99.1, and two pull requests failed in CI for that alone, after `just check` had passed: clippy 1.100.0 reported a lint that 1.99.1 did not (`clippy::double_must_use`), and Cargo 1.100.0 put a test program in another folder of `target/`.

## Decision
- `rust-toolchain.toml` names one exact version of Rust and the components that the checks use: `clippy`, `rustfmt` and `llvm-tools-preview`. rustup reads the file, so `cargo` in this repository is that version on every machine and in CI.
- The version is raised in a pull request of its own, which also corrects what the new version reports.
- It is the version that the repository is checked with, not the oldest version that can build the crates. That one is `rust-version` in the manifests, which is declared before the first release (record 0015).

## Consequences
- A lint that CI reports is one that `just check` reports on a contributor's machine.
- A new lint arrives when the version is raised, not on the day a runner image changes.
- rustup finds the file by walking up from the folder that a command runs in (the rustup book, "Overrides", read on 24 December 2026), so the file binds no one who uses the crates as a dependency or installs the tool.
- A contributor without rustup builds with their own Rust and can meet other lints.
