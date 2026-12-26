# 0070 Confirm only the prepared down

Accepted 26 December 2026. Supersedes the part of record 0062 that allows the run to revert a different plan.

## Context
While one person reviews a column drop, another run can revert that migration. The same count can now select a table drop. A lock held through the question would block other runs for as long as the person takes to answer.

## Decision
Prepare the down without the lock. Keep the current database, the ledger table's UUID, the last checked sequence number and the whole plan. After confirmation, including `--yes`, compare them under the lock before the parse check. A change or a plan now refused ends the run with `down-changed`. An empty plan starts no run.

## Consequences
- Reverting and reapplying a migration can restore the same plan. It advances the sequence number (record 0038).
- A replacement ledger can have identical rows. A nonempty plan needs a visible, nonzero ledger UUID or preparation ends with `ledger-not-identified`.
- The check assumes the ledger remains append-only and writers respect the lock. It does not prevent a change made outside the lock after the check.
- Checked on ClickHouse 27.1.1.785 on 26 December 2026 with the [runner tests](../../crates/housemartin/tests/integration/run/down.rs). The server reports the current database with `currentDatabase()` and the ledger UUID in [system.tables](https://clickhouse.com/docs/reference/system-tables/tables).
