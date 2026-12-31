<!-- rex:codebase -->
## Codebase map

Run one of these commands before you search the tree by hand. Each one prints a tree of the working directory and skips the files that git ignores.

- `rex codebase`: every file.
- `rex codebase --rust-only`: only `.rs` files.
- `rex codebase --with-context`: adds the first sentence of each Rust module's `//!` doc comment to its line.
- `rex codebase --rust-only --with-context`: the Rust modules and what each one is for. Start here in a Rust crate.

Add `--for-human` to write the tree to `CODEBASE.md` instead of printing it, for example `rex codebase --for-human --rust-only --with-context`.

## Code smells

Run this command to find each known problem that was flagged and left in the code. It reads every `.rs` file and skips the files that git ignores.

- `rex smells`: one `path:line` for each `SMELL` flag comment in the Rust files, then the count of them all.

## How the code is built

This project is built with the rex skills for Rust and with ClickHouse's own agent skills. Install or update them with `rex skills` and `clickhousectl skills`.

- Build each feature through the `rex-code-orchestrator` skill, or through `rex-code-lead` for one piece of work. Do not write Rust for this crate outside them.
- Every agent that writes Rust first loads `rex-code-philosophy`, `rex-code-ergonomics` and `rex-code-commenting`.
- Load `rex-code-external-libraries` before you add or upgrade a crate, `rex-code-error-writing` before you write an error type, and `rex-code-folder-management` before you create, split or move a module.
- `serde_json::Value` is forbidden. Model JSON with typed structs and enums. If a case seems to need it, stop and ask a maintainer.
- Tests follow the rex testing skills. The conformance suite is data that those tests run. It does not replace them.
- A test must notice a bug. `just ci` runs mutation tests on the lines a change touches, and a mutant that no test catches fails it. It also measures line coverage and fails below 100% in `housemartin-core` or below 99% across the workspace. `docs/adr/0021-test-floors-and-mutation-tests.md` has the rule. Never exclude a line or skip a mutant without a written reason beside it.
- If a skill and a decision record disagree, stop and ask a maintainer.

## This repository is public

- Write every tracked file for an outside reader. No private names, no local paths, no record of who said what.
- A commit message says what changed and why. It never names an AI tool or its vendor, and it never carries a co-author line or a session link for one. The same holds for pull requests, branch names and tags.
- Work on a branch and open a pull request. Never push to `main`. `CONTRIBUTING.md` has the steps.
- Run `just check` before you open a pull request. CI runs `just ci`, which is `just check` plus the checks that need more tools or a ClickHouse server. Add a new check to the `justfile`, never to the CI file alone.
- A contributor needs only a Rust toolchain, with the C compiler that it needs to link, `just` and `pre-commit`. The build uses that C compiler too, for the TLS library of the command line. Never make `just check` or a git hook depend on another tool. A check that needs one goes in `just ci`, and CI installs the tool at a pinned version with its checksum.
- `rust-toolchain.toml` names the one version of Rust that the repository is built and checked with, on every machine and in CI. Raise it in a pull request of its own, never as part of another change. `docs/adr/0067-the-version-of-rust-is-pinned.md` has the rule.
- The README, `CONTRIBUTING.md` and the `justfile` are what a newcomer reads first. Before you open a pull request, read them against your change. If a statement is no longer true, correct it in the same pull request.
- A pull request's title becomes the whole commit message on `main`. The squashed commit has no body. Keep the description to a line or two. The rule above for commit messages holds for both.
- Do not merge a pull request unless a maintainer has given you that authority. Do not publish to a registry.
- Every crate stays at version 0.0.0 until a maintainer prepares the first release. Never change a version number.
- Maintainer notes may exist in `.private/`, which git ignores. If the folder exists, read `.private/README.md` before you design or build. Never copy from it into a tracked file, and never stage it.

## Docs

Read `docs/README.md` first. It lists every file and what each one holds.

- Before you design or build, read the records in `docs/adr/`. Do not open a decision again without cause.
- Use the words in `CONTEXT.md`. Add a term there before you use a new one in code.
- A change is not done until the docs agree with it. Put the doc edit in the same commit as the code.
- A new design decision gets a new record in `docs/adr/`: title, context, decision, consequences, at most 20 lines. Never rewrite an accepted record. Supersede it with a new one.
- A fact about ClickHouse or about another tool carries the version or the date it was checked against, and its source.
- At the gate for each feature, check that the docs match the code. A feature with stale docs does not pass.

## Project rules

- The name is `housemartin`. Never put "ClickHouse", "clickhouse" or an abbreviation of it in the name of a crate, a binary, a package or a domain. Saying in a description that the crate works with ClickHouse is fine. ClickHouse is a trademark of ClickHouse, Inc.
- This crate is written from the ground up. Read other migration tools to learn how they behave. Do not copy their code.
- The crate must stay portable to other languages. `docs/adr/0002-a-format-a-core-and-a-conformance-suite.md` has the design.
- Choose the design the project will not have to replace. Do not plan a migration or a rewrite.
- Before you say that no crate or tool does something, search the registry itself.
- Measure where you can instead of estimating. In a report, mark each fact as checked, from memory or an estimate.

## ClickHouse

- Before you write or change a table definition or a query, load the `clickhouse-best-practices` skill and apply its rules. This covers the table the crate creates for itself.
- For a design choice, load the `clickhouse-architecture-advisor` skill. For the local server, load the `infra-clickhouse` skill.
- Tests that need a server use a local ClickHouse, through `clickhousectl local` or Docker. Read its address from configuration, never from the code.
- Mark such a test `#[ignore]` with the reason, and use `#[ignore]` for nothing else. It reads `CLICKHOUSE_HOST` and `CLICKHOUSE_HTTP_PORT` and connects as the user `default` with no password. Some tests also create a database user of their own and connect as it. `just ci` needs a server and the cluster, and `just check` needs neither.
- A test of the cluster is marked `#[ignore = "needs a ClickHouse cluster"]` and reads the `CLICKHOUSE_CLUSTER_*` variables of the `justfile`. `just cluster-start` starts the cluster, with no `clickhousectl` or Docker. No test stops or starts a server.
- No test needs ClickHouse Cloud. Do not create a cloud service.
- `just capture` takes new captures of how a real server reads the probes in `conformance/captures/`. It needs a throwaway local server, whose address is in `CLICKHOUSE_HOST` and `CLICKHOUSE_HTTP_PORT`, and it is not part of `just check` or `just ci`.
- The skills for the JavaScript client, chDB, Postgres and ClickStack do not apply to this project.
