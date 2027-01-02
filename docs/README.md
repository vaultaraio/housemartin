# housemartin documentation

| File | Holds |
| --- | --- |
| [adr/](adr/) | One short record for each design decision |
| [format.md](format.md) | The format of a source (file names, versions, numbering, settings, a source read from a folder, a source built into a binary, and the text, the checksum, the sections and the statements of a migration), of the ledger (its columns, its kinds of row and how its rows are read), of the plan of an up, of a down, of an adopt and of a rebuild, of the listing of every migration, of a run on a server or a named cluster (its steps, the lock, the parse check, the outcome of a statement and the error kinds), of a resolve (which statement can be resolved, its steps and its row), of an unlock (naming the lock, the takeover, its steps and its row), of a mark (its steps and its row), of a status (its steps, what it returns and what it needs), of a history (what it reads, what it returns and what it needs), of a prepared down (what confirmation covers), of a dry run (its steps, what it returns, what it needs and the kinds it can end with), and of the command line (its commands, options, output, the JSON of `status` and `history`, exit statuses and error kinds) |
| [recovery.md](recovery.md) | The steps after a run that stopped partway: a statement that failed or got no answer, a down that stopped or whose plan changed, a rebuild that stopped, a parse check that failed, a lock that a dead run left, a ledger of another database or with no binding, and an adopt made by mistake |
| [captures.md](captures.md) | The evidence for the rules on statements: what a real ClickHouse server did, and the probes that show it |
| [../conformance/](../conformance/) | The conformance suite: cases written as data that every implementation runs, and the captures of a real server |
| [../CONTEXT.md](../CONTEXT.md) | The words this project uses, with one meaning each |
| [../AGENTS.md](../AGENTS.md) | The rules for coding agents that work on this repository |
| [../CONTRIBUTING.md](../CONTRIBUTING.md) | How to set up, and how to propose a change |
| [../justfile](../justfile) | The everyday commands |

## Docs change with the thing they describe

A change is not finished until these files agree with it. The doc edit goes in the same commit as the code.

| If you change | Update |
| --- | --- |
| A design decision, or you make a new one | A new file in `adr/` |
| A domain word, or you add one | `CONTEXT.md` |
| The file format or the ledger | [format.md](format.md), and its cases in [../conformance/](../conformance/) |
| A probe, or what a real server answered | [captures.md](captures.md) |
| A command, a flag or an exit code | [format.md](format.md), the part on the command line, and `README.md` |
| What a person does after a run that stopped partway | [recovery.md](recovery.md), and its short form in `README.md` |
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
