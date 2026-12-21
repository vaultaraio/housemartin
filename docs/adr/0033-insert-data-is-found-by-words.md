# 0033 The rules for INSERT data go by words, not by the shape of the statement

Accepted 21 December 2026.

## Context
Records 0024 and 0032 refuse data after `FORMAT` and limit data after `VALUES`. To apply them, a splitter must know whether a statement carries such data. The first rules followed the shape of each INSERT: its table, its column list, its settings, its body and its calls to `input`. That took four rules, and reviews kept finding shapes that they read differently from a server. Tested on ClickHouse 27.1: a format name is always an identifier, so `FORMAT` before `(` never starts data.

## Decision
The splitter does not read the shape of an INSERT. In a statement that holds the word `INSERT`, every later word `FORMAT` must be followed by a name and then by nothing but white space up to the end of the statement. The one exception is a `FORMAT` whose next token is `(`, which is a call to the function `format`. Record 0032 finds data after `VALUES` by the same two words.

## Consequences
- One short rule replaces four. It does not depend on the grammar of INSERT, which grows with each ClickHouse release.
- A port has little to get wrong.
- A column, an alias or a table named `format` is written in backticks in a statement that holds `INSERT`.
- `INSERT ... SELECT ... FORMAT name` followed by another clause is refused.
- The rule is strict on purpose. A later version of the format can loosen it without breaking any existing file.
