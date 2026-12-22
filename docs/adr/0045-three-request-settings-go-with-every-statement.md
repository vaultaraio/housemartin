# 0045 Three request settings go with every statement

Accepted 22 December 2026.

## Context
The ledger records a statement as finished when the server answers with no error, so that answer must mean the work is complete. Checked on ClickHouse 27.1.1.785 on 22 December 2026, with the server's defaults: an `ALTER TABLE ... UPDATE` whose expression fails answered with success at once, and the mutation failed later in the background. A failure after output had started arrived inside a successful answer (checked on 21 December 2026). Async inserts are on by default in that version, and whether the server then waits for the write is one more setting, `wait_for_async_insert`.

## Decision
The runner sends each statement of a migration with three request settings:
- `wait_end_of_query=1`: a failure arrives with an error status and its code.
- `mutations_sync=2`: the answer waits for the mutation, and a mutation that fails is an error.
- `async_insert=0`: an `INSERT` is written when the server answers.

The `SETTINGS` clause of a statement overrides a request setting (checked for `mutations_sync`).

## Consequences
- The three settings are part of the format, so every implementation waits in the same way.
- An author who wants a mutation to run in the background writes `SETTINGS mutations_sync = 0` on that statement.
- A mutation that fails stays in the server's queue (code 341). The statement is unknown, and a person removes the mutation.
- The settings that a cluster needs are chosen with tests on a cluster.
