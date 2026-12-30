# 0076 Read the recorded attempts

Accepted 30 December 2026.

## Context
A status shows what the rows of the ledger add up to: what is applied, what stopped partway and which statement waits for a person. It does not show the rows. To find out whether a statement ran, a person needs each attempt as it was recorded: when, by which user and build, under which query id and with which message of the server. A later row, such as a resolve or a second attempt, changes the state, and the earlier rows could then be read only with a query written by hand.

## Decision
- Add `history`, which only reads. It reads every row in sequence order with every column, has the core check the rows and the database binding, and takes the ledger revision around that read, as a status does.
- Keep the read of the eleven rule columns for every other command, so that none of them needs a new grant.
- Give each `started` row its query id, and mark a start with no outcome row directly after it.
- Leave statement text, stored downs and messages out of the output unless `--details` asks.

## Consequences
- The whole ledger is held in memory.
- The lock, the guard and the rows are read at different moments.
- A mark says nothing about whether the statement took effect.
- The user needs `SELECT` on every column. With the eleven rule columns alone the read fails with code 497 (checked on ClickHouse 27.1.1.785 on 30 December 2026 in the [history tests](../../crates/housemartin/tests/integration/command_line/history.rs)).
