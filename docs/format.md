# The format

Format version 1, a draft that may change until the first release.

This document says what a source is and how an implementation reads it. A source is the set of migrations and the settings that the tool is given. Every implementation, in Rust or in another language, follows these rules, and the cases in [the conformance suite](../conformance/README.md) check them. A change to a rule changes this document and its cases in the same pull request.

This version covers reading a source and its settings, and the text, the checksum, the sections and the statements of each migration. The ledger is not here yet.

## What an implementation is given

The input is a set of files. Each file has a name and its bytes.

- Every file in the source folder is given, and so is every file in its subfolders, at any depth. The bytes are unchanged.
- The name of a file is its path relative to the source folder, with `/` between the parts, on every operating system. A file in a subfolder therefore has a `/` in its name. It is refused with `path-separator`, whatever kind of file it is.
- Each name occurs once. The order in which the files are given does not change the result. An implementation that takes a list must give the same result for the files in any order.
- The file named exactly `housemartin.toml` is the settings file. The implementation finds it by its name, so the caller does not pass the settings apart from the files. If there is no such file, the source gets the default settings.
- A name that differs from `housemartin.toml` only in ASCII letter case, such as `Housemartin.toml`, is refused with `bad-settings-file-name`. It is not the settings file, and ignoring it would give the source the default settings without a message.

## What an implementation returns

It returns the settings and the migrations, or one error.

- The settings are the four values in [the settings file](#the-settings-file), with the defaults where the file or a key is absent.
- The migrations are in ascending order of version. Each has a version, a name, a file name, its bytes, its checksum, the statements of its up, and either the statements of its down or the fact that it is irreversible. The statements are in the order they stand in the file. The bytes are the bytes of the file, unchanged.
- A source with no migration files is valid. Its list of migrations is empty, with either numbering.
- The error is the first problem found, in the order of checks below. It has a kind and details. The text of the message is for people and is not part of the format.

## File names

An implementation looks at each name in ascending byte order of the name. Names are UTF-8, and the order is the order of their bytes.

1. A name that contains `/` or `\` is refused with `path-separator`. This holds for every file, whatever its name ends with.
2. The name `housemartin.toml` is the settings file. It is not a migration. A name that differs from `housemartin.toml` only in ASCII letter case, such as `Housemartin.toml` or `HOUSEMARTIN.TOML`, is refused with `bad-settings-file-name`, so the settings in it are never skipped without a message. Only ASCII letters fold: a name with a letter that is not ASCII is not refused here, and goes on to the next step like any other name. When both `housemartin.toml` and a name in other letter case are given, `housemartin.toml` is the settings file, and the other name is refused at this step.
3. A name that does not end in `.sql` is ignored. The suffix is compared without regard to ASCII letter case, so a name that ends in `.SQL` or `.Sql` is not ignored. It goes on to the next step, which refuses it because the suffix must be lowercase. A migration is never skipped without a message.
4. A name that ends in `.sql` in any ASCII letter case must have this shape, or it is refused with `bad-file-name`:
   - one or more digits `0` to `9`, then
   - an underscore, then
   - a name of one or more lowercase letters `a` to `z`, digits `0` to `9` and underscores, which starts with a letter or a digit, then
   - `.sql` in lowercase.

   Only ASCII counts as a letter or a digit. The digits end at the first underscore, and the name is everything after that underscore up to `.sql`.
5. The digits are the version, as [Versions](#versions) says. A version that is 0 or too large is refused at this step, so it is found in the same pass, in its place in the order of the names.
6. The bytes of a migration file must be UTF-8 text, as [The text of a migration](#the-text-of-a-migration) says, or the file is refused with `migration-not-utf8`.
7. The text of the file is cut into its up and its down, and each into statements, as [The statements of a migration](#the-statements-of-a-migration) and [The sections of a migration](#the-sections-of-a-migration) say. A problem there refuses the file, with one of the error kinds that those parts list. This is the last step for each file, so a file whose name, version or encoding is refused gives that error whatever its text holds.

The first name in byte order that fails any step gives the error. Every name is checked before the versions are compared.

| File name | Result |
| --- | --- |
| `0007_add_trades_table.sql` | version 7, name `add_trades_table` |
| `3_a.sql` | version 3, name `a` |
| `0004_add__column_.sql` | version 4, name `add__column_` |
| `0002_2026_report.sql` | version 2, name `2026_report` |
| `README.md`, `notes`, `0002_b.sql.bak` | ignored |
| `Housemartin.toml`, `HOUSEMARTIN.TOML` | `bad-settings-file-name`: the settings file name in other letter case |
| `houſemartin.toml`, with a long s `ſ` | ignored: `ſ` is not ASCII, so it does not fold to `s` |
| `create_trades.sql`, `_trades.sql`, `0001create_trades.sql` | `bad-file-name` |
| `0001_.sql`, `0001__trades.sql` | `bad-file-name`: the name is empty, or starts with an underscore |
| `0001_Create_trades.sql`, `0001_create-trades.sql`, `0001_create.trades.sql` | `bad-file-name`: a character that is not allowed in a name |
| `0001_a.SQL` | `bad-file-name`: the suffix must be lowercase |
| `0001_straße.sql`, `１_trades.sql` | `bad-file-name`: a letter or digit that is not ASCII |
| `sub/0001_a.sql`, `docs/README.md` | `path-separator` |

## Versions

The version of a migration is its digits, read as a base-10 unsigned 64-bit whole number. Never read it as a floating-point number.

- Leading zeros do not change the version. `0007_a.sql` and `7_b.sql` both have version 7, so one source cannot hold both.
- Version 0 is refused with `version-zero`.
- A number above 18446744073709551615 is refused with `version-too-large`.
- The shape of the name is checked before the value, so a name that is not valid gives `bad-file-name` even if its digits are 0.
- When two or more migrations have the same version, the source is refused with `duplicate-version`. The error names the lowest version that is used twice, and every file that has it, in ascending byte order of the name. This holds for both numberings, and it is checked before the gap rule.

## Numbering

The `numbering` setting decides what the versions of one source must look like.

- **Counter**, the default. After the migrations are in version order, the versions must be exactly 1, 2, 3 and so on up to the last, with no gap. A gap is refused with `version-gap`, and the error names the first missing version, counting from 1. Versions 2 and 3 are missing 1. Versions 1, 2, 4 and 6 are missing 3.
- **Timestamp**. Any versions are allowed, with gaps. Nothing else changes: version 0, a version that is too large and a duplicate are still errors.

## The text of a migration

The bytes of a migration file must be UTF-8 text as RFC 3629 defines it, or the file is refused with `migration-not-utf8`. The check is strict: an overlong form such as C0 AF, and an encoded surrogate (U+D800 to U+DFFF) such as ED A0 80, are not UTF-8. A file in UTF-16 that starts with its byte-order mark (FF FE or FE FF) is not valid UTF-8, so it is refused. An implementation never guesses another encoding: bytes that are valid UTF-8 are read as UTF-8. A file that is ignored is never decoded, so its bytes may be anything. The settings file has its own rule.

The text of a migration is its file decoded as UTF-8, then changed in two ways and no other:

1. One byte-order mark, U+FEFF (the bytes EF BB BF), at the very start is dropped. A mark anywhere else stays, and so does a second mark at the start.
2. Every CRLF, and every CR that is not followed by LF, becomes LF. So CR CR LF becomes two LFs, and so does LF CR.

Nothing else changes: spaces and tabs at the end of a line, a missing final newline, an empty file, and every other character stay as they are. That includes U+0085, U+2028, U+2029, the vertical tab and the form feed, which are line breaks in some other rules but are not line endings here.

In the table, LF, CR and CRLF stand for those line endings, and MARK stands for the byte-order mark U+FEFF.

| Bytes of the file | Text |
| --- | --- |
| `a` CRLF `b` | `a` LF `b` |
| `a` CR `b` | `a` LF `b` |
| `a` CR CR LF `b` | `a` LF LF `b` |
| `a` LF CR `b` | `a` LF LF `b` |
| MARK `a` LF | `a` LF |
| MARK MARK `a` | MARK `a` |
| `a` MARK `b` | `a` MARK `b` |
| `a` LF `b`, with no LF at the end | the same: no LF is added |
| `a`, a space, then LF | the same: the space stays |
| no bytes | no characters |

## The checksum

The checksum of a migration is the SHA-256 of its text, as FIPS 180-4 defines SHA-256, taken over the UTF-8 bytes of the text. It is written as 64 lowercase hexadecimal characters.

The checksum covers the whole text, so the marker line and the down are part of it. Two files that differ only in their line endings, or only in that one starts with a byte-order mark and the other does not, have the same checksum. Any other change gives another checksum, one trailing space included. The bytes that an implementation returns for a migration are still the bytes of the file.

## The statements of a migration

An implementation cuts the text of each migration into SQL statements, so that the runner can send one statement in each request. [The sections of a migration](#the-sections-of-a-migration) says which of them are the up and which are the down. A wrong cut would run the wrong SQL, so where the splitter cannot be sure how a server reads a text, it refuses the file, even if a server accepts it. The rules were checked against ClickHouse 27.1.1.785 on 20 December 2026, and [captures.md](captures.md) has the evidence, under the same headings.

### What a statement is

- The input is the [text of the migration](#the-text-of-a-migration), which holds no CR. Line 1 is its first line, and each LF starts the next.
- The text is read from the start, token by token. A semicolon ends a statement only at the *top level*: outside a string, a quoted name, a comment and a heredoc. Brackets do not matter, so `SELECT (1; 2)` is cut too.
- The *pieces* of the text are the parts between top-level semicolons and [markers](#the-sections-of-a-migration), from the start of the text to its end, in order. A piece that holds nothing but white space and comments is not a statement.
- The text of a statement is its piece, without the semicolon, after every white space character at its two ends is removed, also one that ends a line comment there. Everything else stays as written, comments included.
- The text of a statement may end inside a line comment, as in `SELECT 1 -- note`. So an implementation never adds text after it, such as a `FORMAT` clause, because the comment would swallow it.

White space is exactly these characters: tab, LF, vertical tab (U+000B), form feed (U+000C), space, and the code points U+0085, U+00A0, U+180E, U+2000 to U+200D, U+2028, U+2029, U+202F, U+205F, U+2060, U+3000 and U+FEFF. It is not the Unicode White_Space property, which holds U+1680 and lacks U+200B.

### Tokens

At each place, the first rule that fits gives the token.

1. **White space**, as listed above, one or more characters.
2. **A line comment**: `--`, or `//`, or `#` followed by a space or by `!`. It runs up to the next LF, which is not part of it, or to the end of the text. So `//*` starts a line comment.
3. **A block comment**: `/*`. After it, each `/*` opens a comment inside the comment, and each `*/` closes the last one that is open. Each pair uses both of its characters, and any other character is used alone. The comment ends at the `*/` that closes the first `/*`. So `/* a /* b */ ;c */` and `/*/ ;c */` are one comment each, and `/*/` is not closed.
4. **A string**: `'`. A backslash takes the next character with it, whatever it is. Two quotes in a row are one quote inside the string. A single quote ends it. A *typographic string* runs from `‘` (U+2018) to the first `’` (U+2019), with no escape.
5. **A quoted name**: a backtick or `"`, with the rules of a `'` string for its own quote character. With typographic quotes it runs from `“` (U+201C) to the first `”` (U+201D), with no escape.
6. **A heredoc**: an opening tag, which is a `$`, then zero or more ASCII letters, digits and underscores, then a `$`, such as `$tag$` or `$$`. This shape alone decides. The heredoc ends after the next occurrence of the same tag, letter case included, searched from just after the opening tag. So `$a$a$` holds no closing tag, and `$tag$a$tag$b$tag$` is the heredoc `$tag$a$tag$` and then the word `b$tag$`.
7. **A word**: an ASCII letter, a `_`, or a `$` that opens no heredoc, then any number of ASCII letters, digits, `_` and `$`. A `$` inside a word never opens a heredoc, so `a$b$` is one word.
8. **A number**: an ASCII digit, then any number of ASCII letters, digits, `_` and `.`.
9. **A semicolon**: `;`. It ends the statement.
10. **One other character**: a printable ASCII character that no rule above took, apart from `#`, or the minus sign U+2212. The pair `\G` is one token too, so in `\G$$` the `$$` opens a heredoc.
11. Anything else is refused with `unexpected-character`.

A *significant token* is one that is neither white space nor a comment.

A `.` directly followed by a digit starts a number such as `.5`, unless the last significant token before it is a word, a number, a quoted name, a `)` or a `]`, as in `db.2024_events`. Such a number runs over the digits and underscores after the `.`. If an `e` or `E` comes next, it also runs over that letter, one `+` or `-` if there is one, and the digits and underscores after that. This serves only the check on `.5VALUES` in the next table. The tokens are the `.` (rule 10) and what rule 8 reads after it, so in `.5--` the first check refuses the token `5`.

### Lexical errors

The line of each error is the line where the token starts.

| Error kind | The text | What to write instead |
| --- | --- | --- |
| `unclosed-string` | A string with no end | Close it. |
| `unclosed-quoted-name` | A quoted name with no end | Close it. |
| `unclosed-block-comment` | A `/*` comment with no end, counting the comments inside it | Write one `*/` for each `/*`. |
| `unclosed-heredoc` | An opening tag with no closing tag after it, as in `$tag$abc`, which a server reads as a word | Repeat the tag exactly, or remove the `$`. |
| The four kinds above | The same inside a value after `VALUES`, as in ``VALUES ([`])``, which some column types read as plain text | Write the value as a `'` string. |
| `ambiguous-number-end` | A number directly followed by `--` or `$`, as in `1--2` or `1$x$` | Write a space after the number. |
| `ambiguous-number-end` | A number that ends in `e`, `E`, `p` or `P`, directly followed by a `+` or `-` that no digit directly follows, as in `0x1e-a` | The same |
| `ambiguous-number-end` | A number that starts with a `.`, directly followed by a letter or `$`, as in `.5VALUES` | The same |
| `unexpected-character` | One of the characters below | Remove it, or write it inside a string or a comment. |

The characters of `unexpected-character` are a `#` that is not followed by a space or `!`; an ASCII control character that is not white space (U+0000 to U+0008, U+000E to U+001F and U+007F); and any character above U+007F that is not white space, U+2212, `‘` or `“`, so a lone `’` or `”` too. The error also gives the character as `U+` and at least four uppercase hexadecimal digits.

### The rules for INSERT

The splitter cannot find where the data of an INSERT ends, because a `;` in it can be data. So it [refuses data after `FORMAT`](adr/0024-data-after-format-is-refused.md) (rules 1 to 4), and allows data after `VALUES` only at the end of a section (rule 5).

- The *next* token is the next significant token. *Directly* means with nothing between, not even white space.
- The *depth* is a counter that each `(`, `[` and `{` raises by one and each `)`, `]` and `}` lowers by one. It starts at zero in each statement and never goes below zero.
- A *group* is an opening bracket and every token after it, up to and including the one that brings the depth back to its value before the opening, or up to the end of the statement.
- A *name* is a word or a quoted name, not a number. A keyword such as `INSERT` is a word in any ASCII letter case, never a quoted name.

[The order of the rules](#the-order-of-the-rules) says which problem is the error when a text has more than one.

### Data after FORMAT

1. **Find each INSERT.** It starts where the next token after `INSERT` is `INTO`, at any depth. Rule 2 then starts after that `INTO`. If the body of an earlier INSERT (rule 3) has not started before that `INTO`, the earlier INSERT is given up. From then on, the *depth of the INSERT* is the depth at that `INTO`.
2. **Read the head**, in these steps. A step whose token does not come next is left out.
   1. Skip the word `TABLE`.
   2. Skip the word `FUNCTION`. Then skip a name whose next token is `(`, and that group, or skip a group that starts with `(`. If neither comes next, the head ends.
   3. If there was no `FUNCTION`, skip a name, the *insert table*. If a `.` comes next, skip it and the name after it, which is then the insert table. If no name comes after the `.`, the head ends.
   4. Skip a group that starts with `(`, the column list.
   5. Skip the word `SETTINGS` and every token after it, up to a `VALUES`, `SELECT`, `WITH` or `FORMAT` at the depth of the INSERT or less. Such a word does not end the clause when the token before it is that `SETTINGS`, or a token of token rule 10 other than `)`, `]` and `}`. It is then the name or the value of a setting, as in `SETTINGS param_x = select FORMAT CSV`.
3. **Check the body**, which starts at the next token after the head. If that is `VALUES`, `SELECT` or `WITH`, this INSERT has no data after `FORMAT`, so `INSERT INTO t SELECT 1 FORMAT JSON` is valid. Any other token starts a *format body*. From there to the end of the statement, also through a later INSERT, the next token after each `FORMAT` at the depth of the INSERT or less must be a name, and after that name only white space may come, up to a `;` or the end of the text. This check looks ahead of the lexer, so it comes [before every other problem in what follows the name](#the-order-of-the-rules). If that name is `format`, it is not checked as a `FORMAT`. The error is `insert-format-data`, at the line of the first other character after the name, of the next token if it is not a name, or of `FORMAT` if the statement ends there.
4. **Refuse a call to `input`**, which reads the data after `FORMAT`. A call is a name whose next token is `(`, at any depth, unless the name is the insert table. It calls `input` when it is the word `input`, or a quoted name whose text between the quotes, as written, is `input` or has a `\` in it. The ASCII letter case of `input` does not matter. In a statement with an `INSERT INTO`, such a call is refused with `insert-format-data`, at the line of the name. A call before the first `INSERT INTO` is refused when the lexer has read that `INTO`, and the first such call gives the line.

`INSERT INTO t FORMAT CSV` with nothing after it but white space, up to a `;` or the end of the text, is valid and inserts nothing.

| Refused with `insert-format-data` | What to write instead |
| --- | --- |
| Data after the format name, in any format, `Values` included | `INSERT ... VALUES` or `INSERT ... SELECT` |
| A comment after the format name, also on a later line, and a marker line too: it is data | The comment before `FORMAT`, or after the semicolon |
| `SETTINGS` after the format name: it is data | The settings first, as in `INSERT INTO t SETTINGS async_insert = 0 FORMAT CSV` |
| A call to `input`, also as `INPUT(...)`, as `system.input(...)` or by a quoted name with a `\` | `INSERT ... SELECT` from a table, or `INSERT ... VALUES` |
| An INSERT in parentheses with a `FORMAT`, as in `EXPLAIN AST (INSERT INTO t FORMAT CSV)`: the `)` is data | The INSERT without the parentheses |
| A column `format` in a format body, as in `INSERT INTO FUNCTION f(...) PARTITION BY format` | The column in backticks |
| A column `format` in a SELECT after a table that rule 2 does not read, such as `{t:Identifier}` or `db.2024_events` | The column in backticks |

### Data after VALUES

5. **Find the data after `VALUES`.** A statement *holds data after `VALUES`* when it holds the word `INSERT` and, anywhere after it, the word `VALUES`, at any depth. The data runs from the first such `VALUES` to the end of the statement. So an INSERT inside `EXPLAIN`, `WITH`, `PARALLEL WITH`, `CREATE HANDLER` or parentheses counts. To be on the safe side, so do the table function `values(...)` and a table, a column or an alias named `values`.

**Rule 5a, `statement-after-values`.** A statement that holds data after `VALUES` must be the last one of its [section](#the-sections-of-a-migration). After the `;` that ends it, only white space, comments and more semicolons may follow, up to the end of the section. A marker ends the section, and the next section starts afresh. The first other token is refused, at its own line.

Why: a server reads the data by the type of each column, which the splitter does not know. A `Dynamic` column reads `VALUES ([)); SELECT 2; SELECT [1]])` as one row. Nothing is sent after the data in its section, so nothing runs that the author did not write as a statement, unless a value holds a marker alone on its line: the marker ends the section there.

| Refused with `statement-after-values` | What to write instead |
| --- | --- |
| A statement after an INSERT with data after `VALUES`, in the same section | Put the INSERT last in its section, move what follows into the next migration, or write `INSERT ... SELECT`, as in `SELECT 1 UNION ALL SELECT 2` |
| A statement after `INSERT INTO t SELECT * FROM values(...)` | The same, with a SELECT that does not use `values(...)` |
| A statement after one with a table, a column or an alias `values` after the word `INSERT`, as in `GRANT INSERT ON values TO u` | The name in backticks |

**For features that send statements:** the last statement of each section can still end inside a value, as `VALUES ([))` does in `VALUES ([)); -- ])`. A server that parses before it answers refuses it. For asynchronous inserts that do not wait, and for an INSERT after `EXPLAIN AST`, `EXPLAIN SYNTAX` or `EXPLAIN PIPELINE`, it answers success, because it has not parsed the data.

### Rules 5b to 5e: what the data after VALUES may hold

A server can read this data differently from the splitter, stop at a `;` that the splitter reads inside a token, and silently ignore the rest. These rules refuse the captured shapes, except the two at the end.

A token is *inside brackets* when the depth is 1 or more where it starts, as all the data of an INSERT in parentheses is. Otherwise it is *between the rows*, which includes before the first row and after the last one.

| Token | Inside brackets | Between the rows |
| --- | --- | --- |
| A `'` string | any text, within rules 5c and 5d | the same |
| A line comment, or a block comment with no other `/*` in it | no `;` and no `'` | any text |
| A block comment with another `/*` in it | no `;` and no `'` | no `;` and no `'` |
| A quoted name, a heredoc or a typographic string | no `;` and no `'` | any text, but a server refuses it |
| A semicolon token | refused | ends the statement |

- **Rule 5b, `semicolon-in-values`.** A `;` where the table allows none is refused, at the line where its token starts.
- **Rule 5c, `string-followed-by-word`.** A `'` string directly followed by a word, a number or a heredoc is refused, at the line where the string starts. The error is found when the lexer has read that token: after a lexical error in it, before an error of rule 5b or 5e in it. A `Date` column reads `'2020'01-01'` as a date, and then pairs later quotes differently from the splitter.
- **Rule 5d, `escape-in-values`.** A `'` string that holds `\x` without two hexadecimal digits directly after it is refused, at the line where the string starts. A server takes the next two bytes whatever they are, a closing quote included. `\X` and an escaped backslash before an `x`, `\\x`, are allowed.
- **Rule 5e, `quote-in-values`.** A `'` where the table allows none is refused, at the line where its token starts. If the token holds a `;` too, rule 5b gives the error. A `Dynamic` column reads `VALUES (["'"]), (']); SELECT 2; ')` as one row, `["'"]), (']`, and ignores the rest.

| Refused with | The text | What to write instead |
| --- | --- | --- |
| 5b, 5e | A comment inside brackets with a `;` or a `'` in it | The comment before the INSERT |
| 5b, 5e | A quoted name, a heredoc or a typographic string inside brackets with a `;` or a `'` in it, as in `($$a;b$$)` | A `'` string, with each `'` in it doubled |
| 5b, 5e | A block comment with another `/*` in it, and a `;` or a `'` | The comment before the INSERT |
| 5b | A semicolon token inside brackets | Every bracket closed before the `;`, or the value as a `'` string |
| 5c | `'2020'01-01'` | One string for each value, as in `'2020-01-01'` |
| 5d | `'\x'` or `'\x4'` | Two digits, as in `'\x41'`, or `'\\x'` for a backslash and an `x` |

**These rules close only captured shapes, and two known shapes have no rule.** In `VALUES ([)) -- ]); SELECT 2; ('x')` the splitter reads a comment where the server reads the end of the value, because the splitter counts every kind of bracket, and a `Dynamic` column only the kind that opened its value. In `VALUES (["]), -- "]), ('z')` the splitter reads a quoted name where the server reads a comment. A server can then silently ignore a tail or a row. [Rule 5a](#data-after-values) says what still holds.

## The sections of a migration

The *sections* of a migration are its *up*, the statements that make a change, and its *down*, the statements that undo it. A *marker* ends the up. The text is read in one pass, so the line of an error in the down is a line of the whole file too.

```sql
CREATE TABLE trades (id UInt64, note String) ENGINE = MergeTree ORDER BY id;
-- housemartin:down
DROP TABLE trades;
```

A migration that cannot be undone says so, and has no down:

```sql
ALTER TABLE trades DROP COLUMN note;
-- housemartin:irreversible
```

- The text holds the up, one marker, and what follows it. After `-- housemartin:down` come the statements of the down. After `-- housemartin:irreversible` come only white space, comments and semicolons.
- The up holds at least one statement, and so does the down.
- A *marker* is a line comment, at the top level, whose text with white space removed at its end is exactly `-- housemartin:down` or `-- housemartin:irreversible`, and that has only white space before it on its line. A line starts at the start of the text and after each LF, and nowhere else: U+2028 is white space, not a line end. The same text inside a string, a quoted name or a heredoc is part of that token, and is no marker.
- Any other comment, line or block, is refused with `bad-marker` if it holds `housemartin:` anywhere in it, in any ASCII letter case. This holds wherever the comment stands, inside brackets too, and for a block comment with the line of a marker inside it.
- The `bad-marker` rule finds only that text. A comment without it, such as `-- housemartn:down`, `-- housemartin :down` or `-- housemartin down`, is an ordinary comment: without a right marker the text is refused with `missing-marker`, and if a right marker follows further down, the SQL between the two is part of the up.
- A marker stands only where no statement is open, so the last statement of the up needs its semicolon. The last statement of the down does not.
- The *one-statement rule*: with `one_statement_per_migration = true` in [the settings file](#the-settings-file), the up and the down each hold at most one statement. A piece with no SQL is not a statement, so it does not count.

| Error kind | The text | The line | What to write instead |
| --- | --- | --- | --- |
| `missing-marker` | No marker in the text | The last line of the text: 1 plus the number of LFs, so line 1 for an empty text | After the semicolon of the last statement of the up, the line `-- housemartin:down` and the statements that undo it, or the line `-- housemartin:irreversible` |
| `bad-marker` | A comment that holds `housemartin:` and is not a marker alone on its line, as in `--housemartin:down`, `--- housemartin:down`, `-- housemartin:donw`, `-- Housemartin:down`, `-- see housemartin:down`, `-- -- housemartin:down`, `# housemartin:down`, `/* housemartin:down */`, `/** housemartin:down */` and `SELECT 1; -- housemartin:down` | The line where the comment starts | Exactly `-- housemartin:down` or `-- housemartin:irreversible`, alone on its line, or the comment without `housemartin:` |
| `duplicate-marker` | A marker after another marker, the same or the other | The second marker | One marker only |
| `marker-in-statement` | A marker while a statement is open: a significant token came since the last top-level semicolon or the start of the text. Brackets do not matter. | The marker | A semicolon that ends the statement, before the marker |
| `empty-up` | The first marker, with no statement before it | The marker | The statements of the up, before the marker |
| `empty-down` | `-- housemartin:down` with no statement after it | The marker | The statements that undo the up, or `-- housemartin:irreversible` |
| `statement-after-irreversible` | A significant token other than a semicolon after `-- housemartin:irreversible` | That token | The statement before the marker, or the marker `-- housemartin:down` if the statement undoes the up |
| `second-statement` | With `one_statement_per_migration = true`, a second statement in the up or in the down | The first token of the second statement | The second statement in a migration of its own |

### The order of the rules

The text is read from its start, token by token, and the first problem met is the error. So `statement-after-values`, which is met at the first token of the statement that follows, comes before a lexical error later in that statement. At one token the order is:

1. A lexical error in the token.
2. The rules of this part. For a comment: `bad-marker`, `duplicate-marker`, `marker-in-statement`, `empty-up`, in this order. For the first token of a statement: `statement-after-irreversible` or `second-statement`, which never both fit.
3. Rule 5 of [the rules for INSERT](#the-rules-for-insert). Where more than one of 5b to 5e fits, rules 5c and 5e say which comes first.
4. The other rules for INSERT.

So `second-statement` comes before `statement-after-values`, and `bad-marker` comes before the rules on a comment in the data after `VALUES`.

There is one exception. When a format name has passed these checks, rule 3 for INSERT looks ahead of the lexer at what follows the name. Its error comes before every other problem there, a lexical error or a marker included: `INSERT INTO t FORMAT CSV`, LF, `-- housemartin:down` is `insert-format-data` on line 2, and `INSERT INTO t FORMAT CSV -- housemartin:donw` is `insert-format-data` on line 1.

At the end of the text, the rules for INSERT check the last statement first. Then comes `missing-marker` or `empty-down`.

## The settings file

The settings file is UTF-8 text in TOML, as TOML 1.1.0 defines it. A file that is not UTF-8, or not valid TOML, is refused with `settings-not-toml`. A TOML integer must fit in 64 bits with a sign, from -9223372036854775808 to 9223372036854775807. A file that holds an integer outside that range is not valid TOML, wherever the integer is: under a key that is not a setting, or inside an array or a table. Some TOML readers accept such an integer, so an implementation must check the range itself.

| Key | TOML type | Accepted values | Default |
| --- | --- | --- | --- |
| `format` | integer | `1` only | `1` |
| `numbering` | string | `"counter"` or `"timestamp"`, in lowercase | `"counter"` |
| `one_statement_per_migration` | boolean | `true` or `false` | `false` |
| `ledger_database` | string | letters `A` to `Z` and `a` to `z`, digits and underscores, not empty, not starting with a digit | `"housemartin"` |

- A key that is absent gets its default. An empty file gives every default.
- A key that is not in the table is refused with `unknown-setting`. A table such as `[ledger]`, and a dotted key such as `ledger.database`, are the unknown key `ledger`. When there are several unknown keys, the error names the first in byte order.
- A value of the wrong TOML type is refused with `setting-wrong-type`, which names the key and the type it needs: `integer`, `string` or `boolean`. An integer is not a float, so `format = 1.0` is the wrong type. A boolean is not an integer, and a string is not an integer, so `format = true` and `format = "1"` are the wrong type. A date or a time, an array or a table is the wrong type for every key.
- A `format` that is an integer other than 1 is refused with `unsupported-format`.
- A `numbering` string that is not exactly `counter` or `timestamp` is refused with `unknown-numbering`. Letter case matters.
- A `ledger_database` string that breaks its rule is refused with `bad-ledger-database`. Only ASCII counts as a letter or a digit, there is no limit on the length, and `_ledger` is valid.
- `one_statement_per_migration` turns on the one-statement rule, which is in [The sections of a migration](#the-sections-of-a-migration).

## Order of checks

An implementation reports the first problem it finds, in this order:

1. The settings: find the file named `housemartin.toml`, decode it, parse it and check the range of every integer in it, then check, in this order:
   1. an unknown key,
   2. `format`: its type, then its value,
   3. `numbering`: its type, then its value,
   4. `one_statement_per_migration`: its type,
   5. `ledger_database`: its type, then its value.
2. The file names, one at a time in ascending byte order, each by the steps in [File names](#file-names). A file whose name has a path separator is found in this pass, in its place in the order, and so is a settings file name in other letter case. When both `housemartin.toml` and such a name are given, the settings are read in step 1, so an error in them comes before the refusal of the other name. A migration file that is not UTF-8 is found in this pass too, after the checks of its own name and version and before the next name, so it comes before duplicates and gaps. The text of a migration file is cut into sections and statements in this pass as well, after its UTF-8 check and before the next name, so a problem in the text of a file comes before the checks of the next file, before duplicates and before gaps. Inside the text, [the order of the rules](#the-order-of-the-rules) decides.
3. Duplicate versions.
4. Gaps, with counter numbering only.

## Error kinds

Each error has a stable kind name. A program that must tell errors apart uses the kind. The details are the keys that `expected.json` holds beside `kind` in a conformance case.

| Kind | When | Details |
| --- | --- | --- |
| `settings-not-toml` | `housemartin.toml` is not UTF-8 text, or not valid TOML | none |
| `unknown-setting` | `housemartin.toml` has a key that is not a setting | `key` |
| `setting-wrong-type` | A setting has the wrong TOML type | `key`, `expected` (`integer`, `string` or `boolean`) |
| `unsupported-format` | `format` is an integer other than 1 | `value` |
| `unknown-numbering` | `numbering` is not `counter` or `timestamp` | `value` |
| `bad-ledger-database` | `ledger_database` is not a valid name | `value` |
| `path-separator` | A file name has `/` or `\` in it | `file` |
| `bad-settings-file-name` | A file name is `housemartin.toml` in other ASCII letter case | `file` |
| `bad-file-name` | A name that ends in `.sql` has the wrong shape | `file` |
| `version-zero` | A migration's version is 0 | `file` |
| `version-too-large` | A migration's version is above 18446744073709551615 | `file` |
| `migration-not-utf8` | A migration file is not UTF-8 text | `file` |
| `unclosed-string` | A string that starts with `'` or `‘` has no end | `file`, `line` |
| `unclosed-quoted-name` | A quoted name that starts with a backtick, `"` or `“` has no end | `file`, `line` |
| `unclosed-block-comment` | A `/*` comment has no end, counting the comments inside it | `file`, `line` |
| `unclosed-heredoc` | An opening tag such as `$tag$` has no matching closing tag | `file`, `line` |
| `unexpected-character` | A character that the server's lexer reads as an error stands outside a string, a quoted name, a comment and a heredoc | `file`, `line`, `character` |
| `ambiguous-number-end` | A number is directly followed by `--` or `$`, a number that ends in an exponent letter is directly followed by a sign that no digit follows, or a number that starts with a `.` is directly followed by a letter | `file`, `line` |
| `insert-format-data` | An INSERT carries data after `FORMAT`, or calls `input` | `file`, `line` |
| `statement-after-values` | A statement follows an INSERT that holds data after `VALUES`, in the same section | `file`, `line` (the first token of the statement that follows) |
| `semicolon-in-values` | In the data after `VALUES`, a `;` inside brackets (also in a comment, a quoted name, a heredoc or a typographic string there), or inside a block comment that holds another `/*` | `file`, `line` |
| `quote-in-values` | In the data after `VALUES`, a `'` inside a comment, a quoted name, a heredoc or a typographic string inside brackets, or inside a block comment that holds another `/*` | `file`, `line` |
| `string-followed-by-word` | A `'` string in the data after `VALUES` is directly followed by a letter, a digit, `_` or `$` | `file`, `line` |
| `missing-marker` | The text has no marker | `file`, `line` (the last line of the text) |
| `bad-marker` | A comment holds `housemartin:` and is not a marker alone on its line | `file`, `line` |
| `duplicate-marker` | A marker follows another marker | `file`, `line` (the second marker) |
| `marker-in-statement` | A marker stands while a statement is open | `file`, `line` |
| `empty-up` | The first marker has no statement before it | `file`, `line` |
| `empty-down` | `-- housemartin:down` has no statement after it | `file`, `line` |
| `statement-after-irreversible` | A statement follows `-- housemartin:irreversible` | `file`, `line` (the first token of the statement) |
| `second-statement` | With `one_statement_per_migration = true`, the up or the down holds a second statement | `file`, `line` (the first token of the second statement) |
| `escape-in-values` | A `'` string in the data after `VALUES` holds `\x` without two hexadecimal digits after it | `file`, `line` |
| `duplicate-version` | Two or more migrations have the same version | `version`, `files` |
| `version-gap` | With counter numbering, a version is missing | `missing` |

In the cases, a number is a JSON number, `file` and `files` hold file names as given, and `files` is in ascending byte order. `line` is a JSON number, counted as [What a statement is](#what-a-statement-is) says, and `character` is text such as `U+1680`.
