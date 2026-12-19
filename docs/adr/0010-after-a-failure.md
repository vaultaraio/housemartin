# 0010 After a failure: retry if refused, stop if unknown

Accepted December 19, 2026.

## Context
ClickHouse schema changes are not transactional, so an `up` can stop partway. A failed statement is one of two kinds. Either the server answered with an error, or no answer came back and the statement may have run. Sending a statement a second time when it did run fails for a CREATE and can double the data for an INSERT.

## Decision
The ledger tells the two cases apart.
- **Refused:** the server answered the statement with an error. The next `up` shows that error and retries from that statement.
- **Unknown:** no answer came back, through a lost connection, a timeout or a crash. The next `up` stops until a person resolves it by saying whether the statement ran.

## Consequences
- After a plain SQL mistake the user fixes the file and runs `up` again. Nothing else is needed.
- A statement that may have run is never sent twice without a person's word.
- Which answers count as refused is part of the format. An error saying that a cluster did not finish in time is unknown, not refused.
- In a failed migration, the statements that finished must not change. The failed one and those after it may.
