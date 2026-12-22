# 0052 A test that needs a server is marked

Accepted 22 December 2026.

## Context
Record 0021 measures line coverage and mutation tests with a real ClickHouse server, so both runs must include the tests that need one. `just check` must run with only Rust, `just` and `pre-commit`. A test that returns early without a server would be counted as passed.

## Decision
- A test that needs a server is marked `#[ignore]`, with the reason.
- `just ci` includes the ignored tests, also in the coverage run and the mutation run. It first checks that a server answers, and fails with a message if none does.
- A test reads the address of the server from the environment and holds no address of its own.
- `#[ignore]` has this one use.

## Consequences
- A test that needs a server never passes without running: `cargo test` reports it as ignored.
- `just check` needs no server. `just ci` does.
- A test ignored for any other reason would run in `just ci`, so no test is ignored for another reason.
