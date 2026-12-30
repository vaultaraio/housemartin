# 0075 Resolve only the reviewed ledger

Accepted 30 December 2026. Supersedes the resolve rules in 0042, 0054, 0063 and 0065 where they differ.

## Context
An insert can fail and then succeed on retry. Both attempts have the same migration, section and position. Repeating a resolution for the first attempt can make the next run insert the same data again.

## Decision
- Status gives a ledger revision made from the table’s nonzero UUID and the last checked sequence number. A missing identity or one that changes during the read leaves the revision unavailable.
- Require that revision for every resolution. Check the ledger identity before taking the lock. Under the lock, check the identity and last sequence number against the review before recording the decision.
- An error directs a person to status. Only a status with a verified revision and no observed lock or guard offers resolution commands for a waiting statement.

## Consequences
- A new row anywhere in the ledger calls for another review, even after a lost answer. A fresh review still permits deliberate repairs under record 0037.
- This assumes an append-only ledger and cooperating writers. Stop all writers before replacing tables and use fresh identities for restored ledgers.
- Checked on ClickHouse 27.1.1.785 on 30 December 2026 in the [runner tests](../../crates/housemartin/tests/integration/run/resolve.rs) and [command line tests](../../crates/housemartin/tests/integration/command_line/resolve.rs).
