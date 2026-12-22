# 0047 The server parses every statement of the plan before a run

Accepted 22 December 2026.

## Context
With no refused list (record 0046), a syntax error in the third statement of a migration would leave two statements applied and a third for a person to resolve. `EXPLAIN AST` makes a server parse a statement and run nothing. Checked on ClickHouse 27.1.1.785 on 22 December 2026: it accepted 51 of 52 valid statements of different kinds and changed nothing in the server. The one it refused used a query parameter, which the format does not have. It also refused an `INSERT` whose text with its data is longer than `max_query_size`, although the server runs that `INSERT` under the same limit. With the limit raised to the length of the text, it accepted it.

## Decision
After the plan is made and before the first statement is sent, the runner sends each statement of the plan as `EXPLAIN AST`, with `max_query_size` raised to the length of the request's text. For an up, that includes the down of each migration in the plan. If the server refuses one, the run ends: nothing was sent, and the ledger gets no row.

## Consequences
- A syntax error anywhere in the plan ends the run before it changes anything.
- A down that the server cannot parse is never stored.
- The server does not parse the data after `VALUES`, so a mistake there is found when the statement runs.
- A statement that is longer than `max_query_size` and holds no such data passes the check and fails when it runs (checked with a `CREATE TABLE` of 344 kB: code 62, and no table).
