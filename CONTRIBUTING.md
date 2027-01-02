# Contributing

housemartin is in early development. `housemartin-core` reads a source and its settings, and gives each migration its checksum, the statements of its up and either the statements of its down or the mark that it is irreversible. It also reads the rows of a ledger, given to it as data, and works out their state, and from a source, that state and a command, it makes the plan of an up, of a down or of an adopt, or the two plans of a rebuild. It also lists every migration of a source and a ledger with its state. It also says whether a person may resolve a statement of a ledger. `housemartin` reads a source from a folder, or has one put into a binary by the macro of `housemartin-macros`, carries out an up, a down, an adopt or a rebuild on one server or a named cluster, records a person's resolve of a statement, clears a stale lock, marks a target as disposable or protected, reads the status and history of a target and makes a dry run of an `up`, of a `down` or of an adopt. `housemartin-cli` is the standalone tool, with the commands `check`, `new`, `status`, `history`, `up`, `down`, `adopt`, `rebuild`, `resolve`, `unlock` and `mark`, and the checks around all four crates are in place. This file grows with the project.

## Before you propose a change

- Read the decision records in [docs/adr/](docs/adr/). Each one says what was decided and why.
- Use the words in [CONTEXT.md](CONTEXT.md). One word has one meaning here.
- For anything larger than a small fix, open an issue first and describe the problem. A change that reopens a decision record needs a reason the record did not consider.

## Set up

1. Install Rust with [rustup](https://rustup.rs), with the C compiler that it needs to link, `just` and `pre-commit`. The file `rust-toolchain.toml` names the version of Rust that this repository is built and checked with, here and in CI. rustup reads it: it installs that version when it is absent (the rustup book, `RUSTUP_AUTO_INSTALL`, read on 24 December 2026), and `rustup toolchain install` in this folder installs it with its components at once (tried with rustup 1.29.4 on 24 December 2026). Without rustup, install that version yourself: another one can report other lints. The build uses the C compiler too, because the TLS library of the command line compiles C code (`aws-lc-sys` 0.48.0, measured on 23 December 2026 on macOS 27.2.1: its build used the C compiler alone, with no CMake and no NASM). On that system `just check` and the git hooks need nothing else. pre-commit fetches what its hooks use.
2. Run `just setup` once. It installs the git hooks. When you commit, they check the files, scan what you staged for secrets, and run the format check and the lints. When you push, they run the tests that need no server.
3. Run `just check` before you open a pull request. It runs the hooks on every file, each one once, apart from the secret scan, which reads only what you stage for a commit. It also checks the links in the docs and checks that the version is unchanged.

`just capture` takes new captures of how a real ClickHouse server reads SQL, for the test that checks the splitter against them. It needs a throwaway server and is not part of `just check` or `just ci`.

CI then runs `just ci` on the pull request. That is `just check` plus a secret scan of the whole history, a dependency audit, mutation tests and a check of line coverage. It first checks that a ClickHouse server and the cluster for the tests answer, and the mutation tests and the coverage run include the tests that need them. CI installs the tools for these checks at pinned versions and starts the server and the cluster at a pinned version. You can run any of them yourself with its own recipe if you have what it needs. `just` lists the recipes and says what each one needs. CI builds with the version of Rust that `rust-toolchain.toml` names, the same one that rustup gives you in this folder, so a lint that CI reports is one that `just check` reports on your machine too.

## How a change reaches main

- Work on a branch, or on a fork if you do not have write access, and open a pull request.
- `main` is protected. Nobody pushes to it directly.
- A pull request needs the approval of a code owner. `.github/CODEOWNERS` names them.
- A pull request must be up to date with `main` and must pass the `check` job before it can be merged. That job runs `just ci`.
- A pull request is merged as one squashed commit. Its title becomes the whole commit message, so write the title for a reader of the history. Keep the description to a line or two.

## Tests

- A test must notice a bug. Every pull request runs mutation tests on the lines it changes: the code is altered on purpose, and a test has to fail. A change that no test catches fails the check. CI runs this for you. `just mutants` runs it on your machine if you have `cargo-mutants`, a ClickHouse server and the cluster for the tests. A mutant is judged by the tests of its own package only (cargo-mutants 27.1.0, its help for `--test-workspace`), which is why `housemartin-macros` has inline tests and a doc test of its own.
- Line coverage must be 100% in `housemartin-core` and at least 99% across the workspace. Every pull request checks both floors. A change that leaves line coverage below either one fails the check. CI runs this for you. `just coverage` runs it on your machine if you have `cargo-llvm-cov`, a ClickHouse server and the cluster for the tests; the `llvm-tools-preview` component that it uses is one of the components that `rust-toolchain.toml` names.
- `cargo-llvm-cov` counts a crate with no measured line as 0%, so a core whose lines were not measured fails the check.
- `cargo-llvm-cov` leaves these paths out of the measure: any folder named `tests`, `examples` or `benches`, also inside `src/`, and files named `tests.rs` or ending in `_tests.rs` or `-tests.rs`. Do not give a source file or folder such a name. Build scripts (`build.rs`) are not measured. Everything else that the coverage run compiles is measured, inline `#[cfg(test)]` modules included. Code it does not compile is not measured. That includes code behind a Cargo feature that is off by default and that no crate in the workspace turns on, and code under `#[cfg(not(coverage))]`. The coverage run does not run doc tests, so a line that only a doc example reaches counts as not covered.
- A test run compiles a crate twice: once with its inline tests, and once as the library that the tests in its `tests/` folder use. For each function, the table that `cargo-llvm-cov` prints counts only the one of the two that reached more of its lines. So when only an inline test reaches a line of a function, and only the tests in `tests/` reach its other lines, the table counts that line as missed, and the list of missed lines under the table does not name it. For each function, make the tests in one of the two places reach all of its lines by themselves (measured in this workspace with `cargo-llvm-cov` 0.9.4 on 23 December 2026). The lines of a procedural macro also count when the compiler runs it while the coverage run compiles a test program, which is how the `#[proc_macro]` function of `housemartin-macros` is counted (measured with the same tool on the same day).
- The command line is behind the feature `cli` of `housemartin`, which is off by default. Its tests are in `housemartin`, because a mutant is judged by the tests of its own package, and `housemartin` depends on itself as a dev-dependency to turn the feature on for them (checked with Cargo 1.99.1 on 23 December 2026). Three of them exist on Unix only: the one that checks the clock of `new` against the program `date`, the one that sets a variable that is not UTF-8, and the one that has `sh` read the command of a hint.
- `cargo-llvm-cov` counts the lines that a child process of a test runs. It builds no example, so the one test that runs the example program is left out of the coverage run by `cfg(coverage)` (checked with `cargo-llvm-cov` 0.9.4 on 23 December 2026).
- A line or a mutant that truly cannot be tested is excluded by name, with the reason written beside it. A skipped mutant goes in `.cargo/mutants.toml`.
- [docs/adr/0021-test-floors-and-mutation-tests.md](docs/adr/0021-test-floors-and-mutation-tests.md) has the reasons.
- A test that needs a folder of its own makes it under the folder that cargo gives a test for temporary files, and removes it when the test ends. Cargo gives an inline test no such folder (checked with Cargo 1.99.1 on 23 December 2026), so the inline tests of `housemartin-macros` make theirs in the system's folder for temporary files and remove it in the same way.
- One test of `housemartin` and one of `housemartin-macros` exist on Linux only, because APFS on macOS refuses to create a file whose name is not valid UTF-8, with "Illegal byte sequence (os error 92)" (checked on macOS 27.2.1 on 22 December 2026).
- The tests cannot pass for the user root: one test in each of those two crates takes away the right to read a file, and its failure message gives that reason (checked in a Linux container, Linux 7.0.14, on 22 December 2026 for `housemartin` and on 23 December 2026 for `housemartin-macros`).

### Tests that need a ClickHouse server

- Such a test is marked `#[ignore]` with the reason. `just check` and the hooks leave it out, and `cargo test` reports it as ignored. `just test-all` and `just ci` run it.
- `#[ignore]` is used for nothing else, because `just test-all` and `just ci` would run a test that is ignored for another reason.
- Do not mark a doc example `ignore` either. Those runs report it as passed although it never ran (checked with Rust 1.99.1 on 22 December 2026). Use `text` or `no_run` for an example that must not run.
- A test of the one server reads the address of the server from `CLICKHOUSE_HOST` and `CLICKHOUSE_HTTP_PORT` and connects as the user `default` with no password. It fails if a variable is missing.
- Some tests also create a database user of their own and connect as it. Four of these tests give their user a password, which is a fixed word in the test.
- The default address of the command line is `http://localhost:8123`. Unless `CLICKHOUSE_HOST` and `CLICKHOUSE_HTTP_PORT` name it, no test sends a request to it, but a mutant of the mutation tests can make any test of the command line that runs `status`, `history`, `up`, `down`, `adopt`, `rebuild`, `resolve`, `unlock` or `mark` fall back to it, and that test then sends its requests there. The requests of a `status`, of a `history` or of a dry run only read. An `up` changes a server: it creates the ledger database that the test names, which the test does not drop there, and it sends the statements of its plan until one fails. A `down` first makes a dry run, and then reverts only what the ledger at that address records as applied, so it changes nothing on a server that does not hold the ledger of the test. An `adopt` that goes on past its question, or has `--yes`, creates the ledger database that the test names, which the test does not drop there, and records its migrations in it; it sends no statement of a migration. A `rebuild` reads the mark in the ledger at that address, so on a server that does not hold the ledger of the test it is refused, after it created the ledger database that the test names. A `resolve` checks the identity of the ledger before it takes the lock, so it changes nothing on a server that does not hold the ledger of the test ([record 0075](docs/adr/0075-resolve-only-the-reviewed-ledger.md); checked with the standalone tool on ClickHouse 27.1.1.785 on 30 December 2026). An `unlock` first takes a status, which only reads, and clears a lock only when the ledger database that the test names holds one at that address, so it changes nothing on a server that does not hold the lock of the test. A `mark protected`, and a `mark disposable` that goes on past its question or has `--yes`, creates the ledger database that the test names, which the test does not drop there, and writes a row in it when the mark is new. Every test that sends an `up`, a `down`, an `adopt`, a `rebuild`, a `resolve`, an `unlock` or a `mark` names databases of its own, but before you run the mutation tests, make sure that no server that matters listens at that address.
- With the feature `cli` on, which the tests turn on, the client of the tests needs a root certificate of the system that can be used, and panics without one (`clickhouse` 0.15.3, measured on 23 December 2026).
- Any ClickHouse server on your machine that accepts the user `default` will do, when that user may create a database user, grant to it, change its settings and drop it. A server started with no configuration file allows this (checked on ClickHouse 27.1.1.785 on 23 December 2026, and the change of settings on 24 December 2026). It must be a throwaway server, because the tests create and drop databases and a database user on it.
- Such a test leaves no database on the server, because it drops its databases when it ends, also when it fails, but a run that was killed cannot do that and leaves databases whose names start with `hm_ledger_` or `hm_data_` on the server, and with `hm_cluster_`, `hm_ledger_` or `hm_data_` on the cluster. The database user is dropped in the same way, and a killed run can leave one whose name starts with `hm_user_`.

To start a throwaway server with `clickhousectl`, run the commands below. The lines that start and stop the server were checked with `clickhousectl` 1.0.1 on 22 December 2026. That `clickhousectl local use` puts `clickhouse` on your `PATH` is from the help of `clickhousectl` 1.0.1, read on 31 December 2026, and was not run.

```sh
clickhousectl local clickhouse start          # prints the name and the HTTP port of the server
export CLICKHOUSE_HOST=localhost
export CLICKHOUSE_HTTP_PORT=8123              # the HTTP port that was printed
clickhousectl local use latest                # puts the program clickhouse on your PATH
just cluster-start                            # the cluster for the tests
just test-all
just cluster-stop
clickhousectl local clickhouse stop <name>    # the name that was printed
```

On a first use `clickhousectl local clickhouse start` downloads the latest version of ClickHouse, about 150 MB, and it makes a folder `.clickhouse/` in the current folder, which git ignores by itself (both checked with `clickhousectl` 1.0.1 on 22 December 2026).

`just test-all` and `just ci` also need the cluster, which is three servers on this machine. `just cluster-start` runs the program `clickhouse` on your `PATH`, or the one that `CLICKHOUSE_CLUSTER_PROGRAM` names, and keeps data and logs in `.cluster/`. The tests of the cluster are marked `needs a ClickHouse cluster` and read the `CLICKHOUSE_CLUSTER_*` variables. The `justfile` sets these variables and holds their defaults.

## Dependencies

- CI audits every dependency: known vulnerabilities, yanked versions, the license and the source. `deny.toml` holds the settings.
- A dependency must carry a license on the list in `deny.toml`. A license is added to that list only by decision.
- Dependabot opens a pull request once a week for a new version of a dependency or of an action that CI uses.

## Rules for a change

- Docs change with the thing they describe. Put the doc edit in the same commit as the code.
- A change to the format updates [docs/format.md](docs/format.md) and its cases in [conformance/](conformance/) in the same pull request.
- Keep the instructions true. If a change makes a statement in the README, in this file, in the `justfile` or in the docs wrong, correct that statement in the same pull request.
- A new design decision gets a new record in `docs/adr/`. An accepted record is never rewritten. A later record supersedes it.
- housemartin is written from the ground up. Do not copy code from another migration tool.
- A commit message says what changed and why.
- Every crate stays at version 0.0.0 until a maintainer prepares the first release. Do not change a version number. `just check` refuses a change to it.

## License of contributions

Contributions are licensed under MIT or Apache-2.0, as the [README](README.md#license) states.
