# 0040 The ledger also records what was done to the target as a whole

Accepted 22 December 2026.

## Context
Record 0016 says that `unlock` records who cleared a stale lock. The lock's own table cannot hold that record, because clearing the lock drops it. Setting and removing the disposable mark (record 0014) and a rebuild will need a record too.

## Decision
A row of the ledger may be about the target and not about a migration. Its version is 0, which no migration has. The first such kind is `unlocked`, which holds what the cleared lock said about its holder. `unlock` takes the lock itself before it writes the row, with the next sequence number.

## Consequences
- One sequence orders everything that happened to a target. A reader sees that a lock was cleared between two rows of a statement.
- The ledger is the record of everything the tool did to a target, not only of its attempts to apply a migration.
- The kinds for the disposable mark and for a rebuild are added when those are designed.
