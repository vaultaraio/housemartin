# 0043 The steps of a run

Accepted 22 December 2026.

## Context
A target has no transactions, so the order of a run's steps decides what a failure leaves behind. A check that is made before the first statement is sent leaves nothing behind.

## Decision
An `up` or a `down` takes these steps in order, and ends at the first that fails:
1. Read the source, then check that every server is alive (record 0012). The target is not changed yet.
2. Create the ledger's database if it is missing, take the lock, and create the ledger if it is missing (record 0042).
3. Read the whole ledger and check its sequence (record 0038).
4. Make the plan in the core, which refuses what the earlier records refuse. For an up: a changed file of an applied migration (record 0007), and a pending version below the highest applied one (record 0004). For a down: an irreversible migration in its way (record 0006). For both: a statement that waits for a person, and a migration that the other command left partway (record 0037).
5. Have the server parse every statement of the plan (record 0047).
6. For each statement write `started`, send it, and write its outcome. After the last statement of a migration write `applied` or `reverted`. The first failure ends the run. A write to the ledger that fails also ends it and is not sent again, and if it was a `started` row, its statement is not sent.
7. Release the lock, in every case that the run lives through.

## Consequences
- Steps 1 to 5 change nothing but the ledger's own database and the lock.
- If an outcome cannot be written, the ledger shows the statement as unknown. The run prints the server's answer, so that a person can resolve it at once.
