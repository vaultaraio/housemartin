# 0072 Recovery after an interrupted down

Accepted 29 December 2026. Supersedes the claims about missing outcomes in 0043, overlapping statements in 0048 and the stored down hint in 0065.

## Context
After one reversion, repeating a count selects a different set of migrations. A lost answer can hide a successful write or lock release. Even valid SQL can fail a parse check under a user's query size limit.

## Decision
- Once the down accepts its plan under the lock, keep the highest applied version outside the plan, or 0 for none. On failure report it, the planned count and each confirmed closing row with the original error.
- Check status and inspect the target before reviewing a fresh plan bounded by that version. A completed down needs no continuation.
- A query id identifies one attempt. A later attempt has a new sequence number, so the id cannot prevent overlap. Check that the run and its query have stopped before resolving.
- Only a coded server refusal permits a second parse check without data. A missing answer ends the check with `request-failed`. A failed check alone never warrants a resolution.

## Consequences
- A fresh preview can show new work. Compare it with the original plan before another confirmation.
- Checked on ClickHouse 27.1.1.785 with `clickhouse` 0.15.3 on 29 December 2026 in the [runner](../../crates/housemartin/tests/integration/run/) and [command line](../../crates/housemartin/tests/integration/command_line/) tests.
