# Contributing

housemartin is at the design stage. The four crates are placeholders, and the checks around them are in place. This file grows with the project.

## Before you propose a change

- Read the decision records in [docs/adr/](docs/adr/). Each one says what was decided and why.
- Use the words in [CONTEXT.md](CONTEXT.md). One word has one meaning here.
- For anything larger than a small fix, open an issue first and describe the problem. A change that reopens a decision record needs a reason the record did not consider.

## Set up

1. Install a current stable Rust toolchain, `just` and `pre-commit`. Nothing else is needed. pre-commit fetches what its hooks use.
2. Run `just setup` once. It installs the git hooks. When you commit, they check the files, scan what you staged for secrets, and run the format check and the lints. When you push, they run the tests.
3. Run `just check` before you open a pull request. It runs the hooks on every file, each one once, checks the links in the docs and checks that the version is unchanged.

CI then runs `just ci` on the pull request. That is `just check` plus a secret scan of the whole history, a dependency audit and mutation tests. CI installs the tools for those at pinned versions. You can run any of them yourself with its own recipe if you have the tool. `just` lists the recipes and says which tool each one needs.

## How a change reaches main

- Work on a branch, or on a fork if you do not have write access, and open a pull request.
- `main` is protected. Nobody pushes to it directly.
- A pull request needs the approval of a code owner. `.github/CODEOWNERS` names them.
- A pull request must be up to date with `main` and must pass the `check` job before it can be merged. That job runs `just ci`.
- A pull request is merged as one squashed commit. Its title becomes the whole commit message, so write the title for a reader of the history. Keep the description to a line or two.

## Tests

- A test must notice a bug. Every pull request runs mutation tests on the lines it changes: the code is altered on purpose, and a test has to fail. A change that no test catches fails the check. CI runs this for you. `just mutants` runs it on your machine if you have `cargo-mutants`.
- Line coverage must be 100% in `housemartin-core` and at least 99% across the workspace. The floors are enforced from the first feature. The placeholder crates have nothing to measure.
- A line or a mutant that truly cannot be tested is excluded by name, with the reason written beside it.
- [docs/adr/0021-test-floors-and-mutation-tests.md](docs/adr/0021-test-floors-and-mutation-tests.md) has the reasons.

## Dependencies

- CI audits every dependency: known vulnerabilities, yanked versions, the license and the source. `deny.toml` holds the settings.
- A dependency must carry a license on the list in `deny.toml`. A license is added to that list only by decision.
- Dependabot opens a pull request once a week for a new version of a dependency or of an action that CI uses.

## Rules for a change

- Docs change with the thing they describe. Put the doc edit in the same commit as the code.
- Keep the instructions true. If a change makes a statement in the README, in this file, in the `justfile` or in the docs wrong, correct that statement in the same pull request.
- A new design decision gets a new record in `docs/adr/`. An accepted record is never rewritten. A later record supersedes it.
- housemartin is written from the ground up. Do not copy code from another migration tool.
- A commit message says what changed and why.
- Every crate stays at version 0.0.0 until a maintainer prepares the first release. Do not change a version number. `just check` refuses a change to it.

## License of contributions

Contributions are licensed under MIT or Apache-2.0, as the [README](README.md#license) states.
