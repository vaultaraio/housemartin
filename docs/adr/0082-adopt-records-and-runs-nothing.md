# 0082 Adopt records and runs nothing

Accepted 1 January 2027.

## Context
A database that already holds tables has no ledger that says so. Its migrations must be recorded without running them, or the first `up` fails on the first table that exists.

## Decision
- `adopt --to <version>` records the pending migrations up to the version as applied, one row `adopted` each. There is no bare `adopt` and no other way to name the migrations.
- It writes no migration file and reads nothing from the database but the ledger. It does not check the tables: it takes a person's word.
- It lists what it will record and asks as `down` does. `--yes` skips the question and `--dry-run` changes nothing.
- It is refused as `up --to <version>` is, and also when a migration of its plan is partly applied: that one is finished with `up` and `resolve`.
- No command undoes an adopt.
- A ledger that was made on one server of a cluster is not converted. A person drops or renames its database and adopts.

## Consequences
- Each down is parsed before it is stored, as for an `up`, because a later `down` sends it.
- There is no prepared adopt. The run makes its plan again under the lock, so it can record other migrations than were listed when another run came in between.
