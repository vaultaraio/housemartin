# 0013 The ledger lives in a database of its own

Accepted December 19, 2026.

## Context
Migrations usually create the application's databases themselves, and a rebuild from empty needs them to. A ledger inside one of those databases could not exist before the first migration, and would be lost when that database is dropped. Two applications may also share one server.

## Decision
housemartin creates a database of its own for the ledger and the lock. Its name is `housemartin` by default and can be configured.

## Consequences
- The ledger exists before any migration runs and survives the drop of any application database.
- Two applications on one server each keep their own history, under two names.
- A source run against the wrong name sees an empty history. `status` must show the name in use.
- The account that runs migrations needs the right to create that database, or a person creates it first.
