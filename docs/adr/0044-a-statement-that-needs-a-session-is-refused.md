# 0044 A statement that needs a session is refused

Accepted 22 December 2026.

## Context
The runner sends each statement in a request of its own. Checked on ClickHouse 27.1.1.785 on 21 December 2026: without a session, `USE`, `SET` and `CREATE TEMPORARY TABLE` each answer with success and have no effect on the next request. A migration that relies on one runs to its end and does the wrong thing. A session would not repair this: a later run goes on after the last statement that finished (record 0003), in a new session where the earlier `SET` is gone.

## Decision
The runner uses no session. The core refuses a migration that holds a statement whose only effect is on a session: `USE`, `SET`, and the making of a temporary table. `SET DEFAULT ROLE` changes a user for good and is allowed.

## Consequences
- The error comes when the source is read, at compile time for a built-in source, and never after a run has started.
- A setting goes in the `SETTINGS` clause of the statement that needs it. Checked on 27.1.1.785 on 22 December 2026 for `CREATE TABLE`, `CREATE VIEW`, `CREATE DATABASE`, `ALTER TABLE` and `DROP TABLE`.
- A table is named with its database, because no `USE` chooses one.
- The exact words that mark such a statement, and the error kind, are part of the format, each with a capture.
