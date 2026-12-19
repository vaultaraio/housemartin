# Context

The words this project uses, with one meaning each. Use them in code, tests and docs.

## What is migrated

**Migration** — one numbered change to a database's schema, written as SQL. _Avoid_: script, patch, changeset.
**Version** — the number that puts a migration in order. _Avoid_: id, revision.
**Source** — the full set of migrations given to the tool, from a folder or built into a binary. _Avoid_: migrations directory.
**Target** — the ClickHouse server or cluster that the migrations are applied to. _Avoid_: instance, environment.
**Checksum** — a hash of a migration's text, recorded when the migration is applied. _Avoid_: fingerprint, digest.
**Statement** — one SQL statement inside a migration. The runner sends one statement in each request and the ledger records each one. _Avoid_: query, command.
**Up** — the SQL in a migration that makes the change. Also the command that applies pending migrations. _Avoid_: upgrade.
**Down** — the SQL in a migration that undoes its up. Also the command that runs it. _Avoid_: downgrade, rollback.
**Irreversible** — marked by its author as having no down.

## What the tool records

**Ledger** — the table in the target where the tool records every attempt to apply a migration. _Avoid_: bookkeeping table, history table, schema_migrations.
**Pending** — in the source, not yet applied to the target.
**Applied** — recorded in the ledger as finished, and not reverted since.
**Reverted** — applied, then undone by its down. The ledger keeps both events, and the migration is pending again. _Avoid_: rolled back, downgraded.
**Failed** — recorded in the ledger as started and not finished. A failed statement is either refused or unknown. _Avoid_: dirty.
**Refused** — failed, with the server's error on record. The statement did not run, and the next up retries it.
**Unknown** — failed, with no answer on record. The statement may have run, so a person must resolve it.
**Resolve** — a person's word on whether an unknown statement ran. Also the command that records it.
**Adopt** — recording migrations as applied without running them, for a target that already holds their result. _Avoid_: stamp, baseline.
**Disposable** — said of a target whose data may be destroyed. Only a disposable target can be rebuilt.
**Drift** — the source, the ledger and the target's real schema no longer agree. _Avoid_: mismatch.
**Rebuild** — making an empty database and applying every migration from the first one.

## The parts of the tool

**Plan** — the ordered list of steps the tool will take, worked out in full before anything runs.
**Core** — the part that holds the rules: reading the source, ordering, checksums, planning. It does no input or output.
**Runner** — the part that carries out a plan against a target. _Avoid_: executor, driver.
**Lock** — what stops two runners from applying migrations to one target at the same time.

## Beyond Rust

**Format** — the written rules for migration files and for the ledger, with a version number. Every implementation follows it.
**Conformance suite** — tests written as data, not as Rust, that every implementation must pass.
**Port** — an implementation of the tool for another language. _Avoid_: binding, when a rewrite is meant.
