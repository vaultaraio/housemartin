# 0036 A row marks a migration as applied and holds its down

Accepted 22 December 2026.

## Context
The rows of record 0035 do not say how many statements an up had, so a reader without the file could not tell an applied migration from one that stopped. Record 0006 stores the down when a migration is applied, and record 0010 lets the statements after a failed one change before the retry. A down stored before the first statement could then belong to a file that was corrected since.

## Decision
Three kinds of row are about a migration as a whole:
- `applied`, written after the last statement of the up finished. It holds the checksum of the file and the statements of its down. An irreversible migration has none.
- `reverted`, written after the last stored statement of the down finished.
- `adopted`, written when a migration is adopted. It holds what `applied` holds.

A migration is applied if its latest of these rows is `applied` or `adopted`. Otherwise it is pending. The statements of a down leave the rows of record 0035, marked as down.

## Consequences
- The ledger alone says what is applied, so a build that never held a file can still revert it.
- The stored down and the checksum come from the same file, and the check of record 0007 reads one row.
- After a crash between the last `finished` row and the `applied` row, the next up has nothing to send and writes `applied`.
- A migration that stopped partway has no stored down. Record 0037 covers it.
