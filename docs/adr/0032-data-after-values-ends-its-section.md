# 0032 Data after VALUES ends its section, and holds no other semicolon

Accepted 21 December 2026.

## Context
ClickHouse reads the data after `VALUES` with a reader for the type of each column, and a splitter that reads only the text cannot know the types. Tested on ClickHouse 27.1: a `Dynamic` column read `([)); SELECT 2; SELECT [1]])` as one value, and some readers stopped at a `;` that a lexer reads inside a string, a name or a comment, then ignored the rest without a message. Rules that refused each captured shape kept missing new ones.

## Decision
- A statement that holds an INSERT with data after `VALUES` is the last statement of its section. Only white space, comments and semicolons may follow it there.
- In that data, the only `;` allowed is the one that ends the statement. A semicolon inside a value is written `\x3B` in a `'` string.

## Consequences
- Nothing is sent after such data, so nothing runs that the author did not write as a statement, whatever the column types and the settings.
- A server cannot end the data early at a `;`.
- Seeding several tables takes several migrations, or `INSERT ... SELECT`.
- Some shapes with no `;` are still read differently by a server, so a row can be lost or added. The format document names them.
- Both rules are strict on purpose. A later version of the format can loosen them without breaking any existing file.
