# 0066 An address whose query holds more than a database is refused

Accepted 24 December 2026. Adds to record 0060.

## Context
The client reads `database` from the query of an address and builds the query of each request anew, so a parameter such as `max_execution_time` was accepted and never sent, and nothing said so (`clickhouse` 0.15.3, its source read on 24 December 2026).

## Decision
- A parameter is accepted when it is empty or when its name, after its percent escapes are read, is `database` in lowercase, which is what the client reads. Any other is refused before any request.
- The kind is `parameter-in-address`. The HTTP interface of the server calls what stands in a query a URL parameter, and a setting is one of them.
- The error holds the names of the refused parameters and never a value, because a value can be a secret.
- The check comes after the one for credentials and before the one of the scheme, whose refusal repeats the address.
- The command line gets no option that gives a setting.

## Consequences
- An address that was accepted before, such as one with `?max_execution_time=600`, is now refused.
- A `?` behind a `#` counts as the start of a query, so that no password there is missed.
