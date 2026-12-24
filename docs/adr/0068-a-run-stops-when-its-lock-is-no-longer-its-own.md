# 0068 A run stops when its lock is no longer its own

Accepted 24 December 2026. Adds to records 0016, 0038 and 0043.

## Context
`unlock` can clear the lock of a run that is still alive, and nothing told that run. It went on, wrote a row with a sequence number that the unlock had used, so that every later command refused the ledger until a person repaired it with SQL, and at its end it dropped whatever lock was there.

## Decision
- A run reads its lock before each row that it writes and before it releases. The lock is its own only while the table is there and its comment holds the four values that the run wrote.
- When it is not, the run writes nothing more, sends no further statement, drops nothing and ends with `lock-lost`, which names the statement that was sent and has no outcome row, if there is one.
- A read that fails counts as a failure of the step that it guards, with the kinds that the step already has.
- The read is made where a row is written and at the release, so no row can be written without it.

## Consequences
- A lock that was cleared under a live run leaves at most one statement to resolve, not a ledger that needs SQL. It still is not safe to clear it: the statement that was sent goes on.
- Known limit: between a read and the request that follows it nothing holds the lock. An unlock in that time can still give two rows one number.
- Each row and each release costs one more request. Measured with ClickHouse 27.1.1.785 on 24 December 2026, on a local server and a busy machine: one read of the lock took 0.5 to 0.7 ms (medians of 200 reads), and an up of 20 statements took 107 to 166 ms without the reads and 142 to 213 ms with them, 24 to 58 ms more in each of five pairs (means of 10 runs).
