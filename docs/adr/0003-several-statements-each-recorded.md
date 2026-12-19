# 0003 Several statements in one migration, each recorded

Accepted December 19, 2026.

## Context
ClickHouse's HTTP interface runs one statement in each request, and its schema changes are not transactional. A migration with several statements can therefore stop partway. A tool that records only the whole migration cannot say which statements ran.

## Decision
A migration may hold several statements. The core splits the migration into statements. The ledger records each statement, so a failure names the statement, and a later run continues after the last statement that finished.

## Consequences
- The rules for where a statement ends are part of the format. Every implementation must match them exactly, and the conformance suite carries the cases.
- The ledger holds the position of each statement within its migration.
- A migration with one statement is the simplest case and needs nothing special.
- A project can turn on a check that allows only one statement in each migration.
- A wrong split would run the wrong SQL. The splitting rules are written with that as the first concern.
