# 0024 An INSERT with data after FORMAT is refused

Accepted 19 December 2026.

## Context
ClickHouse accepts an INSERT whose data follows in the same request, for example `INSERT INTO t FORMAT CSV` and then rows of CSV. Tested on ClickHouse 27.1: a semicolon inside such data is data, not the end of a statement. Each data format has its own rules for where the data ends, so a splitter cannot find the end with certainty. A wrong split would run the wrong SQL.

## Decision
A migration that carries data after `FORMAT` is an error. The error is found before anything runs, and at compile time when the source is built in.

## Consequences
- Data in a migration is written as `INSERT ... VALUES` or `INSERT ... SELECT`, which the splitter reads with certainty.
- The format accepts only what it can split for sure.
- A later version of the format can allow such data without breaking any existing file.
