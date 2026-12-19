# Contributing

housemartin is at the design stage. The four crates are placeholders, and the checks around them are in place. This file grows with the project.

## Before you propose a change

- Read the decision records in [docs/adr/](docs/adr/). Each one says what was decided and why.
- Use the words in [CONTEXT.md](CONTEXT.md). One word has one meaning here.
- For anything larger than a small fix, open an issue first and describe the problem. A change that reopens a decision record needs a reason the record did not consider.

## Set up

1. Install a current stable Rust toolchain, `just`, `pre-commit`, `gitleaks` and `trivy`.
2. Run `just setup` once. It installs the git hooks, which run the checks when you commit and when you push.
3. Run `just check` before you open a pull request. CI runs the same recipe, so a check you skip on your machine still runs there.

## How a change reaches main

- Work on a branch, or on a fork if you do not have write access, and open a pull request.
- `main` is protected. Nobody pushes to it directly.
- A pull request needs the approval of a code owner. `.github/CODEOWNERS` names them.
- A pull request must be up to date with `main` and must pass the `check` job before it can be merged. That job runs `just check`: every git hook on every file, a scan of the history for secrets, a check of the links in the docs, and a check that the version is unchanged.
- A pull request is merged as one squashed commit. Its title and description become the commit message, so write them for a reader of the history.

## Rules for a change

- Docs change with the thing they describe. Put the doc edit in the same commit as the code.
- Keep the instructions true. If a change makes a statement in the README, in this file, in the `justfile` or in the docs wrong, correct that statement in the same pull request.
- A new design decision gets a new record in `docs/adr/`. An accepted record is never rewritten. A later record supersedes it.
- housemartin is written from the ground up. Do not copy code from another migration tool.
- A commit message says what changed and why.
- Every crate stays at version 0.0.0 until a maintainer prepares the first release. Do not change a version number. `just check` refuses a change to it.

## License of contributions

Contributions are licensed under MIT or Apache-2.0, as the [README](README.md#license) states.
