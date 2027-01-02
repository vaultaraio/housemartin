# 0084 A rebuild sends only the statements of the migrations

Accepted 2 January 2027.

## Context
Record 0008 names `rebuild`, and record 0014 refuses it on a target that nobody marked. Two setups are ordinary: a source whose first migration creates its own database, and a source whose tables are in the current database of the connection. No one rule finds what to empty in both. A tool that emptied the current database would leave the database of the first setup, so the next `CREATE DATABASE` fails, and it would destroy tables that no migration made.

## Decision
- `rebuild` is refused with `target-protected` unless the target is marked disposable, and it asks no question.
- It is the plan of `down --to 0`, then the plan of an `up` of everything, in one run under one lock. The server parses both before anything is reverted.
- It sends only statements that the author of the migrations wrote. It sends no `DROP` and no `TRUNCATE` of its own, and it empties no database.
- It leaves the rows of a down and of an up, with no new kind.

## Consequences
- A script that says `rebuild` cannot empty a protected target that it was pointed at by mistake. `down --to 0 --yes` and then `up` can, in two runs with a gap in which another run can take the lock.
- What no down removes stays, such as a table made by hand. An irreversible migration refuses a rebuild. For nothing at all left, a person drops the databases of the target and of the ledger by hand and runs `up`.
- The words of record 0008, "drops what the migrations created", mean what their downs drop.
