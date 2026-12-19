# 0022 The ledger records the database user, the build and a label

Accepted 19 December 2026.

## Context
An audit trail must say who made a change. The ledger is a table that many people may be able to read, and it is kept for good. A tool that quietly stores a person's computer login or machine name in it collects more than its users expect.

## Decision
For each statement, the ledger records three things about the run:
- the ClickHouse user that the run connected as, taken from the server
- the build of the program that ran it
- an optional label that the caller passes in, for example a CI run number

Nothing is read from the machine that runs the command.

## Consequences
- The trail answers "which deploy made this change" and "over whose connection".
- A team that wants a person's name in the trail puts it in the label, by its own choice.
- The label is free text. The tool stores it as given and gives it no meaning.
