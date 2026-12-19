# 0023 The ledger keeps the full text of every statement

Accepted 19 December 2026.

## Context
The ledger could hold only a checksum of each statement and leave the text in version control. Then the ledger alone cannot show what ran, and the trail depends on finding the right commit of the source. Record 0006 already stores the down text in full.

## Decision
The ledger stores the full SQL text of every statement it runs, beside its checksum.

## Consequences
- `history` can show exactly what ran, statement by statement, even after a file has left the source.
- A secret written inside a migration, such as a password in `CREATE USER`, is stored in the ledger in plain text. Never put a secret in a migration. Keep it on the server and refer to it by name.
- The check of migrations before a run is the place to flag a statement that carries a secret.
- The ledger grows with the size of the migrations. Schema statements are small.
