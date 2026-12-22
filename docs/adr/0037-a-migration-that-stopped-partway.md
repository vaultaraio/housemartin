# 0037 A migration that stopped partway goes on, or is undone by hand

Accepted 22 December 2026.

## Context
An up or a down can stop at any statement. The target then holds part of a migration, and no stored down matches that part. A stored down cannot be corrected in a file (record 0006), so a stored statement that the server will not run would block its migration for good.

## Decision
The attempt of a migration is the rows of its statements after its latest `applied`, `adopted` or `reverted` row. A migration has stopped partway while a statement of its attempt is done or unknown: it is partly applied if it is pending, and partly reverted if it is applied.
- `up` goes on with a partly applied migration. A statement that is done must not change, and every other statement of the file may. `down` goes on with a partly reverted one, from its stored down.
- No other command changes the target until the migration is whole again.
- `resolve` takes any statement of that attempt. A person undoes a finished statement by hand and resolves it as not run, or runs one by hand and resolves it as ran.
- When no statement of the attempt is done or unknown, the migration is pending, or applied, as it was before the attempt.

## Consequences
- One command covers an unknown statement, a release that is rolled back after its migration stopped, and a stored down that cannot run.
- Only one migration can be in this state, because a run ends at its first failure and the lock allows one run.
- A person can record something false with `resolve`. Each such row names the database user, the build and the label, and the drift check compares the ledger with the target.
