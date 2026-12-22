# 0051 The runner never changes the query size limit

Accepted 22 December 2026. Supersedes the part of record 0047 that raises `max_query_size`.

## Context
Record 0047 raised `max_query_size` for the parse check alone, so a statement that is too long passed the check and was refused when it ran. Checked on ClickHouse 27.1.1.785 on 22 December 2026, where the limit is 262144 bytes:
- A `CREATE TABLE` of 344 kB sent with the limit raised was created, and a plain `ALTER TABLE` on it was then refused with code 229, "would make the table unloadable". A short `ALTER TABLE` sent with the limit set to its own length was refused with the same code.
- A user whose profile fixes the limit was refused with code 452 when a request raised it.
- An `INSERT` of 2248 kB with its data after `VALUES` ran under the limit. `EXPLAIN AST` refused its whole text and accepted its text up to the word `VALUES`.
- `EXPLAIN AST` accepted `GRANT INSERT ON values TO default` whole and refused it cut after `values`.

## Decision
- The runner sends `max_query_size` with no request.
- The parse check sends each statement whole. If the server refuses a statement that holds data after `VALUES`, as the format defines that, the check sends it once more without the data, and the statement passes if the server accepts it then.

## Consequences
- The check and the run apply one limit. A statement that is too long is refused before anything is sent, and a long `INSERT` passes both.
- An account that needs a longer statement gets a higher limit in its profile.
- The last consequence of record 0047 no longer holds.
- A mistake after the word `VALUES` in a statement with no data there, such as a call to the function `values`, can pass the check and fail when it runs.
