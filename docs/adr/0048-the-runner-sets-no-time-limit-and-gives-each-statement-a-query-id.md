# 0048 The runner sets no time limit, and gives each statement a query id

Accepted 22 December 2026.

## Context
A change to a large table can run for hours, and no limit fits every statement. The official client sets no limit on how long a request may take (read in the source of version 0.15.3, which sets a TCP keep-alive of 60 s). When a connection is lost the statement may still be running, and the person who resolves it must be able to find it. Checked on ClickHouse 27.1.1.785 on 22 December 2026: a statement sent with a query id is listed under that id in `system.processes` while it runs, and a second statement with the same id is refused with code 216 until the first ends. `system.query_log` did not exist on that server.

## Decision
- The runner waits for the answer as long as the connection lives. It sets no time limit of its own.
- A connection that ends with no answer makes the statement unknown, with the client's error as the message.
- Each statement is sent with a query id: the name of the ledger's database, a hyphen, and the sequence number of the statement's `started` row.

## Consequences
- A person finds a statement by its id, sees whether it still runs, and can stop it with `KILL QUERY`.
- A statement cannot be sent a second time while it still runs.
- A limit on the server, such as `max_execution_time` in a user's profile, still applies.
- A proxy that cuts idle connections can still end a long statement's connection. Progress headers would keep it alive, but they change how an error arrives (checked on 21 December 2026), so they are not sent.
