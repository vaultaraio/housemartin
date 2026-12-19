# housemartin documentation

| File | Holds |
| --- | --- |
| [adr/](adr/) | One short record for each design decision |
| [format.md](format.md) | The format of a source: file names, versions, numbering, settings, and the text and the checksum of a migration |
| [../conformance/](../conformance/) | The conformance suite: cases written as data that every implementation runs |
| [../CONTEXT.md](../CONTEXT.md) | The words this project uses, with one meaning each |
| [../AGENTS.md](../AGENTS.md) | The rules for coding agents that work on this repository |
| [../CONTRIBUTING.md](../CONTRIBUTING.md) | How to set up, and how to propose a change |
| [../justfile](../justfile) | The everyday commands |

The user guide is added with the code it describes.

## Docs change with the thing they describe

A change is not finished until these files agree with it. The doc edit goes in the same commit as the code.

| If you change | Update |
| --- | --- |
| A design decision, or you make a new one | A new file in `adr/` |
| A domain word, or you add one | `CONTEXT.md` |
| The file format or the ledger | [format.md](format.md), and its cases in [../conformance/](../conformance/) |
| A command, a flag or an exit code | The user guide |
| A rule that coding agents must follow | `AGENTS.md` |
| How to set up, build or check the project | `README.md`, `CONTRIBUTING.md` and the `justfile` |
| A check that a pull request must pass | The `justfile`, so that CI and every machine run the same thing |
| A dependency, or a license that dependencies may carry | `Cargo.toml` and `deny.toml` |

## Decision records

- One decision per file, named `NNNN-short-title.md`, numbered in order.
- Four parts: title, context, decision, consequences. At most 20 lines.
- A record states the technical reason for a decision. It does not record who proposed what.
- An accepted record is never rewritten. To change a decision, write a new record and mark the old one `Superseded by NNNN`.

## Facts about ClickHouse and other tools

A fact that was looked up or tested carries the version or the date it was checked against, and its source.
