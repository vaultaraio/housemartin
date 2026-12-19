# 0006 Down migrations, in the same file, stored when applied

Accepted December 19, 2026.

## Context
Many teams expect to go down as well as up. A down kept in a second file can be orphaned or misnamed, and is reviewed apart from its up. A down read from the current source cannot be run by an older build that never held the migration, which is the usual case when a release is rolled back. Some changes cannot be undone: after a dropped column, the data is gone.

## Decision
- A migration is one file with two sections: the up SQL, a marker line, then the down SQL. One checksum covers the file.
- Every migration has a down or carries an explicit mark that it is irreversible. A migration with neither is an error.
- When a migration is applied, its down is stored in the ledger. A down command runs the stored text, not the text in the current source.

## Consequences
- The marker lines are part of the format.
- Any build can revert a migration, including one that never contained it.
- A plan that would cross an irreversible migration is refused before anything runs.
- Whoever may write to the ledger can plant SQL that a later down runs. Keep write rights on the ledger tight.
