# 0074 The runner bypasses the query cache

Accepted 30 December 2026. Adds to records 0045, 0070, 0071 and 0073.

## Context
The [ClickHouse query cache](https://clickhouse.com/docs/operations/query-cache) can return an old result after a table changes. Reading a cached ledger under the lock let a second `up` repeat an insert and reuse three sequence numbers. It also let a prepared down drop a table after another migration changed it.

## Decision
Send `use_query_cache=0` with every runner request, starting with `SELECT currentDatabase()`. Apply it to a clone of the client for the command. This covers the database binding, ledger rows and UUID, lock and guard, including the reads after confirmation.

## Consequences
- The caller keeps its own cache settings. The runner never clears the server's cache.
- Migration statements inherit the request setting. An explicit `SETTINGS` clause stays as written.
- A status or a dry run can still become outdated as soon as another run changes the target.
- Checked on ClickHouse 27.1.1.785 with `clickhouse` 0.15.3 on 30 December 2026 in the [up](../../crates/housemartin/tests/integration/run/up.rs) and [down](../../crates/housemartin/tests/integration/run/down.rs) tests.
