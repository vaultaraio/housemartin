# 0071 Bind the ledger to the current database

Accepted 26 December 2026. Supersedes the first checks of records 0042, 0043, 0054 and 0057.

## Context
Two clients can use the same ledger with different current databases. An up can then skip a table that was never created there, and its stored down can drop an unrelated table with the same name.

## Decision
Read `currentDatabase()` from the server and keep that database for the command. Create a ledger with its name in a versioned table comment and a constraint on inserts. Check the comment before taking or replacing a lock and whenever the ledger is read, including after creation under the lock. Refuse a missing or unknown binding on an existing table.

## Consequences
- A reader with only `SELECT` on the ledger can see its comment in [system.tables](https://clickhouse.com/docs/reference/system-tables/tables). A direct read distinguishes a hidden table from an absent one.
- A maintainer must verify and bind an older ledger while all writers are stopped. The constraint stops inserts in a different database. Older tools can still report a wrong plan or take a lock.
- The name cannot distinguish databases recreated under the same name. SQL may still name other databases explicitly.
- Checked on ClickHouse 27.1.1.785 on 26 December 2026 with the [runner tests](../../crates/housemartin/tests/integration/run/ledger_database.rs).
