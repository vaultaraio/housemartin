# Contributing

housemartin is at the design stage. There is no code to build yet. This file grows with the project.

## Before you propose a change

- Read the decision records in [docs/adr/](docs/adr/). Each one says what was decided and why.
- Use the words in [CONTEXT.md](CONTEXT.md). One word has one meaning here.
- For anything larger than a small fix, open an issue first and describe the problem. A change that reopens a decision record needs a reason the record did not consider.

## How a change reaches main

- Work on a branch, or on a fork if you do not have write access, and open a pull request.
- `main` is protected. Nobody pushes to it directly.
- A pull request needs the approval of a code owner. `.github/CODEOWNERS` names them.
- A pull request must be up to date with `main` and must pass the `check` job before it can be merged.
- A pull request is merged as one squashed commit. Its title and description become the commit message, so write them for a reader of the history.

## Rules for a change

- Docs change with the thing they describe. Put the doc edit in the same commit as the code.
- A new design decision gets a new record in `docs/adr/`. An accepted record is never rewritten. A later record supersedes it.
- housemartin is written from the ground up. Do not copy code from another migration tool.
- A commit message says what changed and why.

## License of contributions

Contributions are licensed under MIT or Apache-2.0, as the [README](README.md#license) states.
