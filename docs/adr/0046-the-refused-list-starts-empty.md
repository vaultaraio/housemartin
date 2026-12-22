# 0046 The refused list starts empty

Accepted 22 December 2026.

## Context
Record 0025 counts a failure as refused only when its error code proves that the statement never started. Checked on ClickHouse 27.1.1.785 on 22 December 2026, each answer with an error status and its code:
- `DROP TABLE a, missing` gave code 60, and `a` was dropped.
- `RENAME TABLE a TO a2, a2 TO b`, where `b` exists, gave code 57, and `a` was renamed.
- `DROP TABLE g1, g2`, by a user with the right to drop `g1` alone, gave code 497, and `g1` was dropped.
- An `INSERT ... SELECT` of 10000000 rows in blocks of 100000, which calls `formatQuery` on bad SQL at row 3000000, gave code 62, and 2900000 rows stayed.

## Decision
The refused list has no entry. Every failure of a statement that was sent is unknown. The runner stores the code and the message on the `unknown` row. It reads the code from the start of the server's error, `Code: N.`, and stores 0 when the error does not start that way.

## Consequences
- A syntax error, the most common mistake, is caught before anything is sent (record 0047).
- This narrows a consequence of record 0010: to correct the file and run `up` again is enough only for a mistake that the parse check catches.
- After any other failure a person reads the stored error and resolves the statement, most often as not run.
- An entry that is added later may have to name the shape of the statement as well as the code.
- The four statements above become captures with the code that reads an error.
