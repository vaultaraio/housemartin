# The format

Format version 1, a draft that may change until the first release.

This document says what a source is and how an implementation reads it, what the ledger holds and how it is read, what an `up` or a `down` sends, what an `adopt` records, what a `rebuild` does, how every migration is listed with its state, how a run carries that out on a server, how a person resolves a statement, how a person clears a stale lock, how a person marks a target as disposable, how a status and a history read a target, what a prepared down confirms, what a dry run returns, and what the command line takes and prints. A source is the set of migrations and the settings that the tool is given. The ledger is the table in the target where the tool records what it did. Every implementation, in Rust or in another language, follows these rules, and the cases in [the conformance suite](../conformance/README.md) check them. A change to a rule changes this document and its cases in the same pull request.

This version covers reading a source and its settings, [building a source into a binary](#a-source-that-is-built-into-a-binary), the text, the checksum, the sections and the statements of each migration, the [session statements](#session-statements) that are refused, reading the rows of [the ledger](#the-ledger), [the plan](#the-plan) of an `up`, of a `down`, of an `adopt` and of a `rebuild`, [the listing](#the-listing) of every migration, [a run](#a-run) on one server or [a named cluster](#a-named-cluster), [a resolve](#resolve), [an unlock](#unlock), [a mark](#mark), [a status](#status), [a history](#history), [a prepared down](#a-prepared-down), [a dry run](#a-dry-run) and [the command line](#the-command-line) with `check`, `new`, `status`, `history`, `up`, `down`, `adopt`, `rebuild`, `resolve`, `unlock` and `mark`. Not built yet: a ledger inside a database of the engine `Replicated`.

## What an implementation is given

The input is a set of files. Each file has a name and its bytes.

- Every file in the source folder is given, and so is every file in its subfolders, at any depth. The bytes are unchanged.
- The name of a file is its path relative to the source folder, with `/` between the parts, on every operating system. A file in a subfolder therefore has a `/` in its name. It is refused with `path-separator`, whatever kind of file it is.
- Each name occurs once. The order in which the files are given does not change the result. An implementation that takes a list must give the same result for the files in any order.
- The file named exactly `housemartin.toml` is the settings file. The implementation finds it by its name, so the caller does not pass the settings apart from the files. If there is no such file, the source gets the default settings.
- A name that differs from `housemartin.toml` only in ASCII letter case, such as `Housemartin.toml`, is refused with `bad-settings-file-name`. It is not the settings file, and ignoring it would give the source the default settings without a message.

### A source that is read from a folder

An implementation that reads the source folder itself reads each file in it and reads each folder in it in turn. It refuses any other entry: a symbolic link inside the folder is such an entry and is not followed. It refuses a name that is not valid UTF-8. It reads every file before it applies any other rule of this document, so one of these errors comes before every error of the source. The order in which it reads the entries does not change the source, and when more than one entry is refused, the error names one of them.

| Kind | When | The error holds |
| --- | --- | --- |
| `folder-not-read` | The folder that was given cannot be listed | its path, and what the operating system answered |
| `entry-not-read` | A file or a folder below it cannot be read | its path, and what the operating system answered |
| `neither-file-nor-folder` | An entry is neither a file nor a folder | its path |
| `name-not-utf8` | The name of an entry is not valid UTF-8 | its path |

These kinds have no case in the conformance suite. Each implementation tests them on real folders.

### A source that is built into a binary

An implementation that puts a source into a program reads the source folder when the program is compiled, by the rules of [a source that is read from a folder](#a-source-that-is-read-from-a-folder). To agree with a source read from the same folder, it reads every file of the folder and of its subfolders, each with its name and with its bytes unchanged, the settings file and the files that are not migrations included, and gives them to the same rules; what the rules accept is what the binary holds. The four kinds of that part and every error of the source come when the program is compiled.

A relative path is taken from the folder of the project that is compiled, in Rust the folder of the package's manifest, and not from the folder that the compiler runs in. An absolute path is used as given.

This part has no case in the conformance suite. Each implementation tests it by comparing a built-in source with a source read from the same folder.

## What an implementation returns

It returns the settings and the migrations, or one error.

- The settings are the four values in [the settings file](#the-settings-file), with the defaults where the file or a key is absent.
- The migrations are in ascending order of version. Each has a version, a name, a file name, its bytes, its checksum, the statements of its up, and either the statements of its down or the fact that it is irreversible. The statements are in the order they stand in the file. The bytes are the bytes of the file, unchanged.
- A source with no migration files is valid. Its list of migrations is empty, with either numbering.
- The error is the first problem found, in [the order of checks of a source](#order-of-checks-of-a-source). It has a kind and details. The text of the message is for people and is not part of the format.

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

An implementation cuts the text of each migration into SQL statements, so that the runner can send one statement in each request. [The sections of a migration](#the-sections-of-a-migration) says which of them are the up and which are the down. A wrong cut would run the wrong SQL, so where the splitter cannot be sure how a server reads a text, it refuses the file, even if a server accepts it. The rules were checked against ClickHouse 27.1.1.785 on 22 December 2026, and [captures.md](captures.md) has the evidence, under the same headings.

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

The splitter cannot find where the data of an INSERT ends, because a `;` in it can be data. So it [refuses data after `FORMAT`](adr/0024-data-after-format-is-refused.md) by [a rule on words](adr/0033-insert-data-is-found-by-words.md), and [allows data after `VALUES`](adr/0032-data-after-values-ends-its-section.md) only at the end of a section, with no `;` in it but the one that ends it (rule 5).

- The *next* token is the next significant token. *Directly* means with nothing between, not even white space.
- The *depth* is a counter that each `(`, `[` and `{` raises by one and each `)`, `]` and `}` lowers by one. It starts at zero in each statement and never goes below zero.
- A *name* is a word or a quoted name, not a number. A keyword such as `INSERT` is a word in any ASCII letter case, never a quoted name.

[The order of the rules](#the-order-of-the-rules) says which problem is the error when a text has more than one.

### Data after FORMAT

The rule starts at the first word `INSERT` of a statement, at any depth, and ends with that statement: the next one starts afresh. It checks every word `FORMAT` after that `INSERT`, at any depth, unless its next token is `(`. A `FORMAT` before the first `INSERT`, or in a statement with no `INSERT`, is not checked. The next token of a checked `FORMAT` must be a name, and after the name only white space may come, up to a `;` or the end of the text. The name is not checked as a `FORMAT`. Anything else is `insert-format-data`, at the line of the first other character after the name, of the next token if it is not a name, or of `FORMAT` if it is the last significant token of its statement.

Why: [a server takes text as data](adr/0033-insert-data-is-found-by-words.md) only after `VALUES`, or after `FORMAT` and a format name, in an INSERT, and the word `INSERT` always stands before them. A format name is never `(`. A call to `input` takes data from the text of a statement only after such a `FORMAT` clause, so the rule covers it.

`INSERT INTO t FORMAT CSV` with nothing after it is valid and inserts nothing.

| Refused with `insert-format-data` | What to write instead |
| --- | --- |
| Data after the format name, in any format, `Values` included | `INSERT ... VALUES` or `INSERT ... SELECT` |
| A comment after the format name, also on a later line, a marker line included | The comment before `FORMAT`, or after the semicolon |
| `SETTINGS` or another clause after the format name | The clause before `FORMAT` |
| An INSERT in parentheses with a `FORMAT`, as in `EXPLAIN AST (INSERT INTO t FORMAT CSV)` | The INSERT without the parentheses |
| A column, an alias, a table or a setting named `format`, as in `SELECT format FROM f`, `(format)` or `SETTINGS format = 'CSV'` | The name in backticks |

### Data after VALUES

5. **Find the data after `VALUES`.** A statement *holds data after `VALUES`* when it holds the word `INSERT` and, anywhere after it, the word `VALUES`, at any depth. The data runs from the first such `VALUES` to the end of the statement. So an INSERT inside `EXPLAIN`, `WITH`, `PARALLEL WITH`, `CREATE HANDLER` or parentheses counts. To be on the safe side, so do the table function `values(...)` and a table, a column or an alias named `values`.

**The text of a statement without its data** is the text of the statement up to and including its first word `VALUES` that follows a word `INSERT`. It is found so: read the [tokens](#tokens) of the text from its start. Find the first word `INSERT`. After it, find the first word `VALUES`. Both count in any ASCII letter case and at any depth, and only a word counts: a string, a quoted name, a comment and a heredoc are not words. The result is the text from its start to the end of that word `VALUES`. There is none when the text ends, or a [lexical error](#lexical-errors) is met, before that word is found, and nothing after that word is read. So a statement has a text without its data exactly when it holds data after `VALUES`, and [the parse check](#the-parse-check) uses it. The cases in `parse-check/` of the conformance suite check this rule.

**Rule 5a, `statement-after-values`.** A statement that holds data after `VALUES` must be the last one of its [section](#the-sections-of-a-migration). After the `;` that ends it, only white space, comments and more semicolons may follow, up to the end of the section. A marker ends the section, and the next section starts afresh. The first other token is refused, at its own line.

Why: a server reads the data by the type of each column, which the splitter does not know. A `Dynamic` column reads `VALUES ([)); SELECT 2; SELECT [1]])` as one row. Nothing is sent after the data in its section, so nothing runs that the author did not write as a statement, unless a value holds a marker alone on its line: the marker ends the section there.

| Refused with `statement-after-values` | What to write instead |
| --- | --- |
| A statement after an INSERT with data after `VALUES`, in the same section | Put the INSERT last in its section, move what follows into the next migration, or write `INSERT ... SELECT`, as in `SELECT 1 UNION ALL SELECT 2` |
| A statement after `INSERT INTO t SELECT * FROM values(...)` | The same, with a SELECT that does not use `values(...)` |
| A statement after one with a table, a column or an alias `values` after the word `INSERT`, as in `GRANT INSERT ON values TO u` | The name in backticks |

**For features that send statements:** the last statement of each section can still end inside a value, as `VALUES ([))` does in `VALUES ([)); -- ])`. A server that parses before it answers refuses it. For asynchronous inserts that do not wait, and for an INSERT after `EXPLAIN AST`, `EXPLAIN SYNTAX` or `EXPLAIN PIPELINE`, it answers success, because it has not parsed the data.

### Rule 5b: a semicolon in the data after VALUES

**Rule 5b, `semicolon-in-values`.** In the data after `VALUES`, the only `;` allowed is the semicolon token at depth 0 that ends the statement. Every other `;` is refused, at the line where its token starts: a `;` in a string, a typographic string, a quoted name, a comment of any kind or a heredoc, and a semicolon token at depth 1 or more.

Why: a server reads the data by the type of each column, which the splitter does not know. A server was seen to stop at a `;` that the splitter read inside a token, and to ignore the rest of the text without a message. With no `;` in the data, a server cannot end the data early at one.

The way around: write a semicolon in a value as `\x3B` in a `'` string, as in `'a\x3Bb'`, which a `String` column stores as `a;b`. Put a comment that holds a `;` before the INSERT, and close every bracket before the `;` that ends the statement. An `INSERT ... SELECT` holds no data after `VALUES` unless it uses the word `VALUES`.

What the rule does not cover: it does not make a server read the data as the splitter does. Known shapes with no `;` in them are still read otherwise, so a row can be lost or added, as in these two. In `VALUES (["]), -- "]), ('z')`, a `Dynamic` column reads a comment where the splitter reads a quoted name, and the row `('z')` is lost. In `VALUES ('m1') /* x /* y */ ('m2') -- */`, a server ends the comment at the first `*/` and stores the row `('m2')`, which the splitter reads inside the comment. [Rule 5a](#data-after-values) says what still holds.

### Session statements

A *session* is what a ClickHouse server keeps for one client from one request to the next, such as the current database, a setting changed with `SET` and a temporary table. The runner sends each statement in a request of its own, with no session ([record 0044](adr/0044-a-statement-that-needs-a-session-is-refused.md)). A statement that acts on a session alone would therefore do nothing for the statements after it. The format refuses three forms of such a statement: a `USE`, a `SET` other than `SET DEFAULT ROLE`, and a `CREATE TEMPORARY`, also written `CREATE OR REPLACE TEMPORARY`.

A statement is a *session statement* when its first significant token is a word and one row of this table holds. Words are compared without regard to ASCII letter case. *Next* means the next significant token of the same statement.

| The first significant tokens | Where the problem is met |
| --- | --- |
| The word `USE` | At that word |
| The word `SET`, and the next token is not the word `DEFAULT` | At that next token |
| The words `SET`, `DEFAULT`, and the next token is not the word `ROLE` | At that next token |
| The word `SET`, or the words `SET`, `DEFAULT`, and then the statement ends | At the end of the statement: its top-level semicolon, or the end of the text |
| The words `CREATE`, `TEMPORARY` | At the word `TEMPORARY` |
| The words `CREATE`, `OR`, `REPLACE`, `TEMPORARY` | At the word `TEMPORARY` |

- Only a word counts. A quoted name, such as `` `USE` `` or `"DEFAULT"`, a string and a heredoc are not words. The whole word is compared, so `USES`, `USE$db`, `SET_x` and `TEMPORARY_TABLE` are other words.
- White space and comments between the tokens are skipped, because they are not significant tokens.
- The rule starts afresh at each statement. In `CREATE;` followed by `TEMPORARY TABLE x (id UInt64);`, neither statement is a session statement.
- The rule looks at nothing after those tokens, of which there are at most four. It does not check that the statement is valid SQL ([record 0033](adr/0033-insert-data-is-found-by-words.md)), or what a `CREATE TEMPORARY` makes, so `CREATE TEMPORARY VIEW` is refused too.
- It holds for every statement, in the up and in the down, with either kind of numbering, with and without the one-statement rule. No other statement is refused by this rule.

`SET DEFAULT ROLE` is allowed, because it changes a user for good ([record 0044](adr/0044-a-statement-that-needs-a-session-is-refused.md), and the [ClickHouse page on `SET ROLE`](https://clickhouse.com/docs/sql-reference/statements/set-role), read on 22 December 2026). `SET ROLE` is refused, because it changes the session alone.

The error is `session-statement`, with `file` and `line`. The line is that of the first significant token of the statement, the word `USE`, `SET` or `CREATE`, also when the problem is met on a later line. [The order of the rules](#the-order-of-the-rules) says which error wins when a text has more than one problem.

| Refused with `session-statement` | What to write instead |
| --- | --- |
| `USE db` | Name each table with its database, as in `db.trades` |
| `SET name = value` | A `SETTINGS` clause on the statement that needs the setting |
| `CREATE TEMPORARY TABLE`, `CREATE OR REPLACE TEMPORARY TABLE` | A plain table, dropped by a later statement when it is no longer needed |

Not refused: the same words elsewhere than at the start, as in a column, a table or an alias named `use`, `set` or `temporary`, `ALTER TABLE ... UPDATE x = 1`, `ALTER TABLE ... MODIFY SETTING`, a `SETTINGS` clause, `CREATE TABLE` and `CREATE OR REPLACE TABLE`; and the words in a string, a quoted name or a comment.

Why, fact by fact:

- `USE`, `SET` and `CREATE TEMPORARY TABLE`: checked on ClickHouse 27.1.1.785 on 21 December 2026, without a session, each answers with success and has no effect on the next request. [Record 0044](adr/0044-a-statement-that-needs-a-session-is-refused.md) has this, the statements for which a `SETTINGS` clause was checked, and the fact that `SET DEFAULT ROLE` changes a user for good.
- `SET ROLE`: the [ClickHouse page on `SET ROLE`](https://clickhouse.com/docs/sql-reference/statements/set-role), read on 22 December 2026, says "`SET ROLE` only changes the current session and therefore takes no `ON CLUSTER` clause." It says of `SET DEFAULT ROLE`: "Sets default roles to a user."
- `CREATE OR REPLACE TEMPORARY TABLE`: checked on ClickHouse 27.1.1.785 on 22 December 2026, with two requests and no session. The first answered with success (HTTP status 200). The second, a `SELECT` from that table, answered with code 60, an unknown table.
- What the server answered to each form in one request is in [captures.md](captures.md#session-statements), captured on ClickHouse 27.1.1.785 on 22 December 2026. One request cannot show that a statement has no effect on the next one, so the captures are not the source for that.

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
3. Rule 5 of [the rules for INSERT](#the-rules-for-insert).
4. The rule on data after `FORMAT`.
5. The rule on [session statements](#session-statements).

So `second-statement` comes before `statement-after-values`, and `bad-marker` comes before rule 5b on a comment in the data after `VALUES`.

For session statements this means:

- At the first token of a statement, `statement-after-irreversible`, `second-statement` and `statement-after-values` come before `session-statement`.
- A lexical error in a token comes before a `session-statement` that the same token would show: `SET 'abc` is `unclosed-string`. A `session-statement` that an earlier token shows comes before a lexical error in a later one: `USE 'abc`, `SET ROLE 'abc` and `CREATE TEMPORARY 'abc` are `session-statement`.
- A comment stands before the token after it, so `bad-marker` and `marker-in-statement` come before a `session-statement` that a later token would show: `SET /* housemartin:x */ a = 1` is `bad-marker`.

The three rules on where a statement may stand are met at the first token of a statement, whatever that statement is. A `SET` or a `CREATE` shows what it is only at a later token. With the session rule after them, all three forms give the same error for the same mistake: a `USE` and a `SET` after `-- housemartin:irreversible` are both `statement-after-irreversible`. A session statement never fits at one token together with rule 5b or with the rule on data after `FORMAT`, because both need the word `INSERT` earlier in the same statement, and only the words `SET`, `DEFAULT`, `CREATE`, `OR` and `REPLACE` can stand before the token that shows a session statement.

There is one exception to the order of the five steps. When a format name has passed these checks, the rule on data after `FORMAT` looks ahead of the lexer at what follows the name. Its error comes before every other problem there, a lexical error or a marker included: `INSERT INTO t FORMAT CSV`, LF, `-- housemartin:down` is `insert-format-data` on line 2, and `INSERT INTO t FORMAT CSV -- housemartin:donw` is `insert-format-data` on line 1.

At the end of the text, the rules for INSERT check the last statement first, then the rule on session statements. Then comes `missing-marker` or `empty-down`. So a text with no marker that ends in `SET` is `session-statement`.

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

## The ledger

The ledger is one table in the target where the tool records what it did to the target. Each row is one event, and no row is ever changed or deleted ([record 0034](adr/0034-the-ledger-is-one-table-of-events.md)). No column says whether a migration is applied: an implementation reads the rows in order and works it out. This part says what the table holds and how its rows are read.

### The table

The table carries a [database binding](#the-database-binding) even when it has no rows. The binding has its own version and leaves the row format unchanged.

| Column | Type | Meaning |
| --- | --- | --- |
| `seq` | `UInt64` | The sequence number of the row: 1 for the first row, and 1 more for each row after it |
| `at` | `DateTime64(3, 'UTC')`, default `now64(3)` | The server's clock when the row was written, for people only |
| `kind` | `LowCardinality(String)` | What the row records, one of [the kinds of row](#the-kinds-of-row) |
| `format` | `UInt16` | The format version that the row was written under |
| `version` | `UInt64` | The migration's version, or 0 on a row about the target |
| `name` | `String` | The migration's name |
| `section` | `LowCardinality(String)` | `up` or `down`, on a row about a statement |
| `position` | `UInt32` | The place of the statement in its section, counted from 1, and 0 on other rows |
| `text` | `String` | The text of the statement, on a `started` row |
| `checksum` | `String` | The migration's [checksum](#the-checksum), on an `applied` or `adopted` row |
| `down` | `Array(String)` | The *stored down*: the statements of the down, on an `applied` or `adopted` row. It is empty when the migration is irreversible. |
| `ran` | `Bool` | A person's resolution on a `resolved` row: whether the statement ran |
| `error_code` | `UInt32` | The server's error code on a `refused` or `unknown` row, or 0 if there is none |
| `message` | `String` | The server's message on a `refused` or `unknown` row, and what the cleared lock said on an `unlocked` row |
| `elapsed_ms` | `UInt32` | How long the statement took in milliseconds, as the runner measured it, on a row that gives its outcome |
| `user` | `LowCardinality(String)`, default `currentUser()` | The database user |
| `build` | `LowCardinality(String)` | [The build](adr/0049-where-the-build-and-the-label-come-from.md): the text that names the program that ran the command |
| `label` | `String` | The text that the caller passed for the run |

The engine is `MergeTree`. The table is sorted by `seq` alone and has no partition key ([record 0039](adr/0039-the-ledger-is-a-mergetree-table-written-one-row-at-a-time.md), [record 0041](adr/0041-the-columns-and-the-sort-order-of-the-ledger.md)). The format fixes the columns, the sort order and the meaning of each row, and not the variant of the engine, which follows the kind of target. A column that a kind does not use holds the default of its type: 0, an empty string, an empty list or `false`. No column is `Nullable`.

The columns `at`, `error_code`, `message`, `elapsed_ms`, `user`, `build` and `label` are for people. No rule of the format decides anything by them, and only [a history](#history) reads them, to show them.

### The kinds of row

A row is about a statement of a migration, about a migration as a whole, or about the target. Every row has `seq`, `at`, `kind`, `format`, `user`, `build` and `label`. The last column of the table lists what else each kind uses.

| Kind | About | Written | Uses |
| --- | --- | --- | --- |
| `started` | a statement | Before the statement is sent | `version`, `name`, `section`, `position`, `text` |
| `finished` | a statement | When the server answers the statement [with no error](adr/0045-three-request-settings-go-with-every-statement.md) | `version`, `name`, `section`, `position`, `elapsed_ms` |
| `refused` | a statement | When the statement failed with an error on the refused list, which proves that it never started. [The list has no entry yet](adr/0046-the-refused-list-starts-empty.md), so every failure is `unknown` | `version`, `name`, `section`, `position`, `error_code`, `message`, `elapsed_ms` |
| `unknown` | a statement | After any other failure, a lost connection included | `version`, `name`, `section`, `position`, `error_code`, `message`, `elapsed_ms` |
| `resolved` | a statement | When a person says whether the statement ran | `version`, `name`, `section`, `position`, `ran` |
| `applied` | a migration | After the last statement of the up finished | `version`, `name`, `checksum`, `down` |
| `reverted` | a migration | After the last statement of the stored down finished. In a [rebuild](#the-plans-of-a-rebuild), also for an irreversible migration, with no statement sent | `version`, `name` |
| `adopted` | a migration | When a migration is adopted, without running it | `version`, `name`, `checksum`, `down` |
| `unlocked` | the target | When a person clears the lock | `version` (which is 0), `message` |
| `disposable` | the target | When a person marks the target as disposable | `version` (which is 0) |
| `protected` | the target | When a person marks the target as protected | `version` (which is 0) |

[Record 0035](adr/0035-a-statement-leaves-a-row-before-it-is-sent-and-a-row-for-its-outcome.md) has the rows of a statement, [record 0036](adr/0036-a-row-marks-a-migration-as-applied-and-holds-its-down.md) those of a migration and [record 0040](adr/0040-the-ledger-also-records-what-was-done-to-the-target.md) those of the target.

### What is read

An implementation is given the rows of a ledger, each with the eleven columns that a rule reads: `seq`, `kind`, `format`, `version`, `name`, `section`, `position`, `text`, `checksum`, `down` and `ran`. The rows may be given in any order, and the order does not change the result. The implementation puts them in ascending order of `seq` itself, comparing the numbers as numbers.

It returns [the state](#the-state-of-a-ledger) or one error.

### The checks of a ledger

The implementation takes the sequence numbers that occur, in ascending order. For each number it makes these five checks in this order. The first check that fails is the error, and reading stops. So a ledger gives one error, the first in a fixed order.

1. **The number is the expected one.** The expected number is 1 for the lowest number, and 1 more than the number before for each later one. If it differs, the error is `sequence-number-gap`, and `missing` is the expected number. So rows 1, 2 and 4 are missing 3, rows 2 and 3 are missing 1, and rows 0 and 1 are missing 1, because the first row is not 1.
2. **The number occurs once.** If two or more rows have it, the error is `duplicate-sequence-number`, and `seq` is the number. This comes before the checks of either of those rows, because two rows with one number have no order between them. Check 1 comes first, so rows 1, 3 and 3 give `sequence-number-gap`.
3. **The format version is 1.** Otherwise the error is `unknown-row-format`, and `value` is the number in the row.
4. **The kind is one of the eleven**, compared exactly, letter case included. Otherwise the error is `unknown-row-kind`, and `value` is the text in the row.
5. **The row fits its kind**, as the table below says. Otherwise the error is `bad-row`. It names no column, because a row can break several rules at once.

The errors of checks 3 to 5 have the sequence number of the row as `seq`. A newer version of the format may add a kind, so a row that gives `unknown-row-format` or `unknown-row-kind` may be a valid row that a newer build wrote ([record 0042](adr/0042-the-ledger-is-created-on-first-use.md)).

A row *fits* its kind when the columns that the kind uses hold what this table asks:

| Kind | What must hold |
| --- | --- |
| `started` | `version` is at least 1, `section` is exactly `up` or `down`, `position` is at least 1, and `text` is not empty |
| `finished`, `refused`, `unknown`, `resolved` | `version` is at least 1, `section` is exactly `up` or `down`, and `position` is at least 1 |
| `applied`, `adopted` | `version` is at least 1, `checksum` is exactly 64 characters, each `0` to `9` or `a` to `f`, and no statement in `down` is empty. An empty list is allowed. |
| `reverted` | `version` is at least 1 |
| `unlocked`, `disposable`, `protected` | `version` is 0 |

A column that the table does not name for a kind is not checked for that kind, whatever it holds. The `name` is never checked. *Empty* means no characters at all, so a text of white space is not empty.

### The state of a ledger

The *state* is what the rows say when they are read in order of `seq`.

- A migration is in the state when at least one row about a statement or about a migration has its version. The migrations are in ascending order of version.
- Its **name** is the `name` of its latest row, whatever the kind of that row.
- It is **applied** when the latest of its `applied`, `adopted` and `reverted` rows is `applied` or `adopted`. Otherwise it is **pending**, also when it has none of the three.
- When it is applied, the state holds the `checksum` and the stored down of that latest `applied` or `adopted` row.
- Its **attempt** is the rows of its statements after its latest `applied`, `adopted` or `reverted` row. With none of the three, it is all the rows of its statements.
- A **statement** of the attempt is named by its section and its position. Position 1 of the up and position 1 of the down are two statements. The statements are listed with the up before the down, and by ascending position inside each.
- The **state of a statement** is given by its latest row in the attempt, whichever kinds came before it:

| Latest row | State of the statement |
| --- | --- |
| `finished`, or `resolved` with `ran` true | done |
| `refused`, or `resolved` with `ran` false | to send again |
| `unknown`, or `started` | waiting for a person |

- The **text of a statement** is the `text` of its latest `started` row in the attempt. It is absent when the attempt holds no `started` row for it. A `started` row from before the attempt does not count.
- A migration has **stopped partway** while at least one statement of its attempt, of either section, is done or waiting for a person. It is then **partly applied** if it is pending, and **partly reverted** if it is applied. A statement to send again does not count ([record 0037](adr/0037-a-migration-that-stopped-partway.md)).
- An `unlocked`, `disposable` or `protected` row changes no migration, wherever it stands between the rows of one. Version 0 is never a migration.
- The target is **disposable** when the latest of its `disposable` and `protected` rows is `disposable`. Otherwise it is **protected**, also when the ledger holds neither ([record 0014](adr/0014-protected-unless-marked-disposable.md), [record 0083](adr/0083-the-mark-of-a-disposable-target-is-a-row-of-the-ledger.md)).

Nothing else is checked when a ledger is read. A `reverted` row for a migration that was never applied, a gap in the positions and a `finished` row with no `started` row before it are all accepted.

As an example, take these rows, all with `format` 1, `version` 1, the name `create_trades` and the section `up`:

| `seq` | `kind` | `position` | `text` |
| --- | --- | --- | --- |
| 1 | `started` | 1 | `CREATE TABLE trades (id UInt64) ENGINE = MergeTree ORDER BY id` |
| 2 | `finished` | 1 | |
| 3 | `started` | 2 | `ALTER TABLE trades ADD COLUMN note String` |
| 4 | `unknown` | 2 | |

Migration 1, `create_trades`, is pending and partly applied. Its first statement is done and its second is waiting for a person, each with the text of its `started` row. A fifth row, `resolved` for position 2 with `ran` false, would make the second statement one to send again. The migration would stay partly applied, because the first statement is done.

## The plan

A *plan* is what an `up`, a `down` or an `adopt` will do to a target, worked out in full before anything is sent. It lists the migrations that the command touches, in order, each with the statements to send and the row that closes it. An implementation works it out from the source, [the state of the ledger](#the-state-of-a-ledger) and the command. Nothing is sent while the plan is made, and a command that is refused sends nothing. A `rebuild` has [two plans](#the-plans-of-a-rebuild).

### The commands

| Command | Meaning |
| --- | --- |
| `up` | Apply every pending migration of the source. |
| `up --to N` | The same, but stop at version N, N included. |
| `down N` | Revert the N applied migrations with the highest versions. N is at least 1. |
| `down --to N` | Revert every applied migration with a version above N. So `down --to 0` reverts every applied migration. |
| `adopt --to N` | Record every pending migration of the source with a version of N or below as applied, without sending any statement of it. |
| `rebuild` | Revert every applied migration, then apply every migration of the source. Only on a disposable target. |

The N of `--to` is an unsigned 64-bit whole number, 0 included, and so is the N of `down N`, which cannot be 0. A `down` with no argument does not exist ([record 0008](adr/0008-the-command-line-tool.md)). This part takes the command as data. It does not say how a command line is read.

### What is given and what is returned

For an `up` or an `adopt` an implementation is given a source that it accepted, the state of a ledger that it accepted, and the command. For a `down` it is given the state and the command, and no source: a `down` runs the stored down, so it works with a source that no longer holds the migration ([record 0006](adr/0006-down-migrations.md), [record 0050](adr/0050-an-applied-migration-whose-file-is-not-in-the-source.md)). It returns a plan or one error. For a `rebuild` it is given the source and the state, and returns two plans or one error. The error is the first problem in [the order of the checks of a plan](#the-order-of-the-checks-of-a-plan).

In this part a migration *has a file* when the source holds a migration with its version. It is *applied* or *pending* as the state says. A migration that the ledger does not hold is pending and its attempt is empty.

### What a plan holds

A plan holds each migration that it touches, in the order in which they are carried out: ascending version for an `up` or an `adopt`, descending version for a `down`. A plan with no migration is valid and means that there is nothing to do. For each migration it holds:

- its version,
- its name: for an `up` or an `adopt` the name in the source, for a `down` the name in the state,
- the statements to send, in ascending position, each with its position in its section, counted from 1, and its text. The list may be empty.
- the *closing row*, which is written after the last statement ([record 0036](adr/0036-a-row-marks-a-migration-as-applied-and-holds-its-down.md)). For an `up` it is `applied`, with the checksum of the file and the texts of the statements of its down, in order. That list is empty when the migration is irreversible. For a `down` it is `reverted`. For an `adopt` it is `adopted`, with what `applied` would hold.

The plan of an `up` or of an `adopt` also holds the versions of the applied migrations that have no file in the source, in ascending order. When there is at least one, the target is *ahead* of the source ([record 0050](adr/0050-an-applied-migration-whose-file-is-not-in-the-source.md)). The checks below refuse every such migration that is not above the highest version of the source, unless the source holds no migration. Record 0050 speaks of applied migrations only, so a target is not ahead because of a migration that stopped partway.

### The plan of an up

The migrations of the plan are the migrations of the source that are pending, in ascending version. With `--to N` they are only those with a version of N or below.

For each one, every statement of the up of the file is sent, at its position from 1, unless the attempt of that migration holds a statement with the section `up`, that position and the state *done*. So a statement to send again is sent. Statements of the section `down` in the attempt are not looked at. The name, the checksum, the texts and the down all come from the source.

A migration whose statements are all done is in the plan with no statement and its closing row: a run that ended between the last statement and the `applied` row is finished this way ([record 0036](adr/0036-a-row-marks-a-migration-as-applied-and-holds-its-down.md)).

### The plan of a down

The migrations of the plan are the applied migrations that the command chooses, in descending version: with `down N` the N with the highest versions, and with `down --to N` every one with a version above N.

For each one, every statement of its stored down is sent, at its position from 1, unless the attempt holds a statement with the section `down`, that position and the state *done*. Statements of the section `up` in the attempt are not looked at, and neither is a done statement at a position beyond the stored down.

### The plan of an adopt

An `adopt` records migrations as applied without running them, for a target that already holds their result ([record 0082](adr/0082-adopt-records-and-runs-nothing.md)). The plan of `adopt --to N` is the plan of `up --to N`, with two differences:

- No statement is to send. The list of statements of every migration is empty, whatever its attempt holds.
- The closing row of every migration is `adopted`. It holds what the `applied` row of the `up` would hold: the checksum of the file and the texts of the statements of its down, in order. That list is empty when the migration is irreversible.

An `adopt` is refused for every reason that `up --to N` is refused, in the order of the checks of that `up`. It is also refused with `migration-partly-applied` when a migration of its plan is partly applied: that migration is finished with `up` and `resolve`, and not adopted. A pending migration whose attempt holds only statements to send again is not partly applied, so it is adopted.

Nothing is compared with the target. An `adopt` takes a person's word that the target holds the result of the migrations. An `adopt` with no `--to` does not exist.

### The plans of a rebuild

A `rebuild` reverts every applied migration and applies every migration of the source again, on a target that is marked disposable ([record 0084](adr/0084-a-rebuild-sends-only-the-statements-of-the-migrations.md), [record 0085](adr/0085-a-rebuild-passes-an-irreversible-migration.md)). It is two plans, carried out in this order in one run:

1. The plan of `down --to 0` on the state of the ledger, with one difference: an irreversible migration does not refuse it. It holds every applied migration in descending version, each with its stored down. An applied migration whose stored down is empty is in it with no statement and the closing row `reverted`: nothing is sent for it, and its row is written in its turn.
2. The plan of an `up` of every migration of the source on an empty state. It gives the same plan as the state that the first plan leaves, because there nothing is applied and nothing has stopped partway.

A `rebuild` is refused with `target-protected` when the target is [protected](#the-state-of-a-ledger), and this check comes first. It is then refused with `statement-waiting-for-a-person` and with `migration-partly-applied`, as a `down` is and in that order. It is never refused with `irreversible-migration`: the mark says that the data of the target may be destroyed, and what an irreversible migration did to a table goes when the down of the migration that made the table drops it. After those checks no reason of an `up` is left, so the source is not compared with the ledger. So a file that was edited since it was applied is applied as it is now, and an applied migration with no file is reverted and not applied again.

Both plans are made before anything is sent. A rebuild sends no statement of its own: it sends the statements of the stored downs and of the files, and it leaves the rows that a `down` and an `up` leave. There is no kind of row for a rebuild. When nothing is applied the first plan is empty, and when the source holds no migration the second one is. When an irreversible migration itself created something that no other down removes, that thing stays, so the `up` fails on the statement that creates it again, unless that statement says `IF NOT EXISTS`, and the error names the statement. A rebuild also fails when an irreversible migration removed something that an older down drops: that down fails, and the error names the statement.

### The refusals of a plan

| Kind | Command | When | Details |
| --- | --- | --- | --- |
| `statement-waiting-for-a-person` | every one | A statement of any migration in the ledger is waiting for a person ([record 0010](adr/0010-after-a-failure.md), [record 0035](adr/0035-a-statement-leaves-a-row-before-it-is-sent-and-a-row-for-its-outcome.md)) | `version`, `section`, `position` |
| `migration-partly-reverted` | `up`, `adopt` | A migration is partly reverted ([record 0037](adr/0037-a-migration-that-stopped-partway.md)) | `version` |
| `migration-partly-applied` | `down`, `adopt`, `rebuild` | A migration is partly applied ([record 0037](adr/0037-a-migration-that-stopped-partway.md)). For an `adopt`, a migration of its plan | `version` |
| `version-not-in-source` | `up`, `adopt` | With `--to N`, the source holds no migration with version N ([record 0008](adr/0008-the-command-line-tool.md)) | `version` (the N that was given) |
| `version-not-applied` | `down` | With `--to N`, N is not 0 and no applied migration has version N ([record 0008](adr/0008-the-command-line-tool.md)) | `version` (the N that was given) |
| `down-count-too-large` | `down` | With `down N`, fewer than N migrations are applied ([record 0008](adr/0008-the-command-line-tool.md)) | `count` (the N that was given), `applied` (how many migrations are applied) |
| `applied-migration-changed` | `up`, `adopt` | The file of an applied migration has another checksum than its latest `applied` or `adopted` row ([record 0007](adr/0007-a-reverted-file-may-be-edited.md)) | `version`, `file` |
| `applied-migration-missing` | `up`, `adopt` | An applied migration has no file, and its version is below the highest version in the source ([record 0050](adr/0050-an-applied-migration-whose-file-is-not-in-the-source.md)). With a source that holds no migration this never holds | `version`, `name` (the name in the state) |
| `pending-below-applied` | `up`, `adopt` | A pending migration of the source has a version strictly below the highest version that the ledger shows as applied or partly applied ([record 0069](adr/0069-a-partly-applied-migration-blocks-earlier-versions.md)). This holds with both kinds of numbering, even when the higher migration has no file or is above the limit of `up --to` | `version`, `file`, `highest_applied` (that highest version) |
| `done-statement-changed` | `up`, `adopt` | A done statement of the up of a pending migration was changed or removed, as below ([record 0010](adr/0010-after-a-failure.md), [record 0037](adr/0037-a-migration-that-stopped-partway.md)) | `version`, `position` |
| `irreversible-migration` | `down` | A migration that the down would revert is irreversible: its stored down is empty ([record 0006](adr/0006-down-migrations.md)) | `version` |
| `target-protected` | `rebuild` | The target is protected: the latest of its `disposable` and `protected` rows is not `disposable`, or it has neither | none |

`file` is the name of a file of the source, as given, and `section` is `up` or `down`.

For `pending-below-applied`, a partly applied migration never blocks its own retry. A pending migration whose attempt holds only statements to send again no longer blocks an earlier one. A statement waiting for a person still takes precedence over the order check.

For `done-statement-changed`, take each statement of the section `up` in the attempt of a pending migration that is done and has a text on record. It is changed when the up of the file has no statement at its position, or has one whose text is not the same, byte for byte. A done statement with no text on record is not compared, and a statement to send again is not compared.

The rule also holds for a pending migration with no file, because such a migration has no statement at any position, so its done statement with a text on record is refused, whatever its version. The reasons: a done statement must not change ([record 0010](adr/0010-after-a-failure.md)), and nothing else changes the target until the migration is whole again ([record 0037](adr/0037-a-migration-that-stopped-partway.md)). That record names this case, a release that is rolled back after its migration stopped, and its remedy: a person undoes the done statements by hand and resolves them as not run, or the file comes back. A pending migration with no file whose done statements have no text on record, or that has only statements to send again, is not refused and is not in the plan.

### The order of the checks of a plan

A command that is refused gives one error, the first in this order. The checks cover every migration, including one above the N of `up --to N`. Every version is compared as a number.

For an `up`:

1. `statement-waiting-for-a-person`: the lowest version with such a statement, then the up before the down, then the lowest position.
2. `migration-partly-reverted`: the lowest version.
3. `version-not-in-source`.
4. Every version that occurs in the source or in the ledger, in ascending order. For each version, in this order:
   1. `applied-migration-changed`,
   2. `applied-migration-missing`,
   3. `pending-below-applied`,
   4. `done-statement-changed`, at the lowest position.

For a `down`:

1. `statement-waiting-for-a-person`, as for an `up`.
2. `migration-partly-applied`: the lowest version.
3. `version-not-applied` or `down-count-too-large`, by the command.
4. `irreversible-migration`: the migrations that the down would revert, in descending version.

For an `adopt`:

1. The checks of an `up` with the same `--to N`, in their order.
2. `migration-partly-applied`: the migrations of the plan, in ascending version.

For a `rebuild`:

1. `target-protected`.
2. `statement-waiting-for-a-person`, as for an `up`.
3. `migration-partly-applied`: the lowest version.

### What a plan does not check

Nothing else is checked when a plan is made. In particular:

- A `down` compares no text. It sends the stored down.
- An `adopt` compares nothing with the target.
- A done statement of the other section is never compared with a file or used to skip a statement. Both sections count when deciding whether a migration has stopped partway.
- The name in the ledger is not compared with the name in the source.
- A statement to send again is not compared, even when the file no longer has its position.
- The versions that put the target ahead are not cut at the N of `up --to N`.
- A `down` looks for an irreversible migration only among those that it would revert. So `down --to N` is accepted when N itself is irreversible or partly reverted, and its plan is empty when N is the highest applied version.

### An example of a plan

The source has one file, `0001_create_trades.sql`:

```sql
CREATE TABLE trades (id UInt64) ENGINE = MergeTree ORDER BY id;
ALTER TABLE trades ADD COLUMN note String;
-- housemartin:down
DROP TABLE trades;
```

The ledger holds the four rows of [the example of a ledger](#the-state-of-a-ledger), so the second statement is waiting for a person. An `up` is refused with `statement-waiting-for-a-person`: version 1, section `up`, position 2. After the fifth row, `resolved` with `ran` false, the plan of an `up` holds one migration: version 1, `create_trades`, one statement to send, `ALTER TABLE trades ADD COLUMN note String` at position 2, and the closing row `applied` with the checksum of the file and the down `DROP TABLE trades`. A `down 1` is refused with `migration-partly-applied` at version 1, because the first statement is done.

## The listing

A *listing* is every migration of a source and a ledger, each with its state and with each reason that an `up` is refused because of it ([record 0056](adr/0056-a-listing-gives-every-migration-its-state.md)). It is given a source that an implementation accepted and [the state of a ledger](#the-state-of-a-ledger) that it accepted, and it returns the list. It never returns an error. The words *has a file*, *applied* and *pending* mean what they mean in [the plan](#what-is-given-and-what-is-returned).

### Which migrations are listed

Take every version that occurs in the source or in the state, in ascending order, compared as numbers. A version is listed when it has a file, or the state shows it as applied, or the state shows it as partly applied. So a migration is left out exactly when it has no file, is pending and has not stopped partway: for example one that was reverted and whose file is gone, or one that has only statements to send again and no file.

### What an entry holds

- The version.
- The **name**: the name in the state when the ledger holds the migration, also when it is pending there, and else the name in the source. The two names are not compared.
- The **file**: the name of the file, as given, or nothing when the source holds no file.
- The **state**, one of `applied`, `partly-reverted`, `partly-applied` and `pending`. An applied migration that has [stopped partway](#the-state-of-a-ledger) is `partly-reverted` and not also `applied`. A pending one that has stopped partway is `partly-applied` and not also `pending`.
- The **reasons**: none or more. Each one is an error of [the plan](#the-refusals-of-a-plan), with the same kind and details.
- Whether it is **ahead**. Here the word is said of one migration: it is applied, it has no file, and its version is above the highest version in the source. With a source that holds no migration, every applied migration is. So an applied migration with no file is either ahead or has the reason `applied-migration-missing`, never both. A pending migration is never ahead.

The reasons of one migration stand in this order:

1. `statement-waiting-for-a-person`, one for each statement of the attempt that is waiting for a person, the up before the down, then by ascending position.
2. `migration-partly-reverted`, when the migration is partly reverted.
3. For an applied migration, also a partly reverted one: `applied-migration-changed` or `applied-migration-missing`, as [the refusals of a plan](#the-refusals-of-a-plan) say.
4. For a pending migration: `pending-below-applied` when it has a file, then one `done-statement-changed`, at the lowest position, as the same part says.

### The listing and the plan

An `up` with no `--to` is refused exactly when the listing holds a reason. Its error is the first `statement-waiting-for-a-person` in the list, else the first `migration-partly-reverted`, else the first reason of the list. So it is the first one in [the order of the checks of a plan](#the-order-of-the-checks-of-a-plan). When the plan is made, what it calls ahead is the versions of the migrations that are ahead in the listing.

`version-not-in-source`, and every refusal of a `down`, is about a command, not about a migration, so a listing holds none of them.

### An example of a listing

The source has three files. `0001_create_trades.sql`:

```sql
CREATE TABLE trades (id UInt64) ENGINE = MergeTree ORDER BY id;
-- housemartin:down
DROP TABLE trades;
```

`0002_add_columns.sql`:

```sql
ALTER TABLE trades ADD COLUMN note String;
ALTER TABLE trades ADD COLUMN venue String;
-- housemartin:down
ALTER TABLE trades DROP COLUMN venue;
ALTER TABLE trades DROP COLUMN note;
```

`0003_create_quotes.sql`:

```sql
CREATE TABLE quotes (id UInt64) ENGINE = MergeTree ORDER BY id;
-- housemartin:down
DROP TABLE quotes;
```

The ledger shows migration 1 applied. Of the up of migration 2, statement 1 is done and statement 2 is waiting for a person. The listing holds:

| Version | Name | File | State | Reasons | Ahead |
| --- | --- | --- | --- | --- | --- |
| 1 | `create_trades` | `0001_create_trades.sql` | `applied` | none | no |
| 2 | `add_columns` | `0002_add_columns.sql` | `partly-applied` | `statement-waiting-for-a-person` (version 2, section `up`, position 2) | no |
| 3 | `create_quotes` | `0003_create_quotes.sql` | `pending` | none | no |

An `up` is refused with that reason. The case `conformance/listing/a-statement-waits-in-the-second-of-three` holds this example.

## A run

A *run* is one use of `up`, of `down`, of `adopt`, of `rebuild`, of `resolve`, of `unlock` or of `mark`, on one server or on [a named cluster](#a-named-cluster). This part covers a run of `up`, of `down`, of `adopt` or of `rebuild`, the part [Resolve](#resolve) says what a run of `resolve` does, the part [Unlock](#unlock) what a run of `unlock` does, and the part [Mark](#mark) what a run of `mark` does. The facts about a server in this part were checked against ClickHouse 27.1.1.785 on 22 December 2026.

The runner sends `use_query_cache=0` with every request, starting with `SELECT currentDatabase()` ([record 0074](adr/0074-the-runner-bypasses-the-query-cache.md)). This includes status, history, dry runs and both preparing and executing a down. A cached ledger can hide a completed migration even under the lock. The runner overrides the setting on a copy of the caller's client and leaves the caller's own requests alone.

### A named cluster

A command can be told the name of a cluster: the name under which the configuration of the servers lists it in `system.clusters`. It then keeps one ledger and one lock for all the servers of the cluster ([record 0081](adr/0081-one-ledger-for-a-named-cluster.md)). The facts in this part were checked against ClickHouse 27.1.1.785 on 31 December 2026.

**Every command that talks to a server** checks how the ledger is kept, right after `SELECT currentDatabase()`, with one request, here for the ledger's database `housemartin`:

```sql
SELECT (SELECT groupArray(cluster) FROM (SELECT cluster FROM system.clusters GROUP BY cluster HAVING max(is_local) AND count() > 1 ORDER BY cluster) WHERE (SELECT count() FROM system.tables WHERE database = 'system' AND name = 'zookeeper') > 0), (SELECT any(engine) FROM system.tables WHERE database = 'housemartin' AND name = 'ledger')
```

The first value lists the clusters that hold this server and at least one more row. It is empty on a server with no keeper. A stock server holds only the cluster `default` with one row (also checked with 26.12.12.6 on 30 December 2026). The second value is the engine of the ledger, and empty when there is none. When the server answers with code 497, because the account may not read `system.clusters`, the list counts as empty and the engine is read alone, with `SELECT engine FROM system.tables WHERE database = 'housemartin' AND name = 'ledger' LIMIT 1`. Any other failure of either request is `request-failed`. Then, in this order:

1. A ledger whose engine starts with `Replicated` when no cluster is named, and any other ledger when one is, gives `cluster-differs`.
2. With no cluster named, a list that is not empty gives `cluster-not-named`.

**A run** with a cluster named next sends this query with `skip_unavailable_shards=0`, because with 1 a server that does not answer is not counted:

```sql
SELECT count() FROM clusterAllReplicas('main', system.one)
```

A server that does not answer fails it with code 279, and a name that no cluster has with code 701. The run then ends with `cluster-not-whole` before it creates, locks or writes anything. The count is the quorum of the run. A status, a history, a dry run and the preparation of a down make no such check.

A run of `up`, of `down`, of `adopt`, of `rebuild`, of `resolve` or of `mark` then sends ``CREATE DATABASE IF NOT EXISTS `housemartin` ON CLUSTER `main` `` before it takes the lock, with no look first, so that a server that was added to the cluster gets the database. An unlock does not send it.

In the statements that create, replace and drop the ledger's database, the table `ledger` and the table `lock`, `ON CLUSTER` and the name of the cluster follow the name of the database or table, and the request has `wait_end_of_query=1`. Without it a refused `CREATE TABLE ... ON CLUSTER` was answered with HTTP 200 and the error inside the body in 2 of 20 sends.

The table `ledger` has the columns, the sort order, the comment and the constraint of [one server](#the-ledgers-database-and-table), and this engine and setting:

```sql
ENGINE = ReplicatedMergeTree('/clickhouse/housemartin/{database}/ledger', '{server_uuid}')
ORDER BY seq
SETTINGS replicated_deduplication_window_seconds = 3153600000
```

The path names no shard, so every server holds every row. The name of a replica is the server's own ID, so no server needs a macro (three active replicas and a quorum write read on the third, on 27.1.1.785 and on 26.11.20.21, 31 December 2026). The window of seconds is long so that one rule holds on both kinds of target: the last 10000 inserts decide whether a repeat of a row is dropped. On a cluster the constraint holds the name of the database as text and guards nothing, and the runner's own check of the [binding](#the-database-binding) is the guard.

With a cluster named, every request of the command has `distributed_ddl_task_timeout=-1`, so a statement that says `ON CLUSTER` is waited for, however long it takes. The reads of rows of the ledger (of all rows, of one row back and of a history) have `select_sequential_consistency=1`. In a run they and the insert of a row also have `insert_quorum=<the count>` and `insert_quorum_parallel=0`. No statement of a migration has any of these three.

### The steps of a run

A run of `up`, of `down`, of `adopt` or of `rebuild` takes these steps in this order ([record 0043](adr/0043-the-steps-of-a-run.md)). A run of `adopt` is the run of an `up` whose plan holds no statement to send. The parse check therefore covers only the downs that it will store, and step 6 writes only the closing rows.

A run of `rebuild` takes the same steps with its [two plans](#the-plans-of-a-rebuild): step 4 makes both, step 5 checks both, and step 6 carries out the plan of the down and then the plan of the up. Steps 1 to 3 come before the mark is read, so on a target with no ledger a `rebuild` that is refused has created the ledger's database and its empty table `ledger`, as [`mark`](#mark) does. A rebuild reports each failure as it is, also while it reverts, where a `down` reports an interrupted down.

1. Read the current database with `SELECT currentDatabase()` and make the checks of [a named cluster](#a-named-cluster). For a [prepared down](#a-prepared-down), compare the database and ledger with the confirmation. Check [the database binding](#the-database-binding) before making any change.
2. Create [the ledger's database](#the-ledgers-database-and-table) if it is missing, take [the lock](#the-lock), and create the table `ledger` if it is missing.
3. [Read the whole ledger](#what-is-read-and-written), check its database binding under the lock, then [check its rows](#the-checks-of-a-ledger).
4. Make [the plan](#the-plan). For a [prepared down](#a-prepared-down), check it against the confirmation.
5. Make [the parse check](#the-parse-check).
6. Carry out the plan, one migration after another. For each statement, write its `started` row, [send it](#sending-a-statement) and write [its outcome](#the-outcome-of-a-statement). After the last statement of a migration, write its closing row.
7. Release the lock.

The run ends at the first step that fails, and that failure is the error of the run. A run that took the lock attempts to release it even after an error, provided the lock is still its own. Before each row that it writes and before the release, a run reads [its lock](#the-lock), and it stops when the lock is no longer its own. If release also fails, the first error stands. A failed release request may still have removed the lock. Check `status` before considering an `unlock`. A run that does not live to step 7, because its process ends or the caller drops it, leaves the lock, and may leave a statement with a `started` row and no outcome.

A down that fails after step 4 reports the original error kind and details, the number of migrations planned, the versions whose `reverted` rows this run confirmed in order, and the original stopping version ([record 0072](adr/0072-recovery-after-an-interrupted-down.md)). The stopping version is the highest applied version the plan would keep in the ledger read at step 3, or 0 when none would remain. Unconfirmed writes may still have reached the ledger. When only step 7 fails, every planned reversion is confirmed.

A run with an empty plan takes steps 1 to 4 and 7.

A run can repeat one write: the [insert of a ledger row](#what-is-read-and-written) that got no answer. The reads of the lock and of a row are sent many times and change nothing.

### The database binding

The *current database* is the name the server gives in answer to `SELECT currentDatabase()` at the start of a command ([record 0071](adr/0071-bind-the-ledger-to-the-current-database.md)). Every later request of that command specifies this database, even if the user's default changes. A migration can still name tables in other databases. The check compares names exactly, so it cannot detect a database recreated under the same name.

The Rust client sends settings after the database on both queries and inserts (`clickhouse` 0.15.3, `src/query.rs` and `src/insert_formatted.rs`, read on 26 December 2026). If a caller supplied a `database` setting, the runner replaces it with the selected name. Otherwise an empty setting could override the name and select a new default mid-run. Checked on ClickHouse 27.1.1.785 on 26 December 2026 with the [runner tests](../crates/housemartin/tests/integration/run/ledger_database.rs).

The *database binding* is the comment of the table `ledger`. It is a JSON object with exactly one member, `housemartin:database:v1`, whose value is the nonempty current database name as a string. The runner reads it from [system.tables](https://clickhouse.com/docs/reference/system-tables/tables) by the ledger's database and table name. A different name gives `database-differs`. An existing ledger without a visible, recognized binding gives `ledger-not-bound`, including for an empty, malformed or unsupported comment. See [a ledger with no binding](recovery.md#a-ledger-with-no-binding).

Before creating a database, taking a lock or taking one over, a run checks the binding. If the metadata shows no table it tries ``SELECT seq FROM `housemartin`.ledger LIMIT 0`` directly. Only code 60 or 81 from that read permits first use. A success requires reading the comment again, since another run may just have created the ledger. Other request errors end the run with `request-failed`.

Every successful direct read of the ledger rows requires a fresh check of the binding before using those rows. This includes a read after `CREATE TABLE IF NOT EXISTS` under the lock. A status, history or dry run uses the direct read of the rows to establish absence, without creating anything. A failed metadata request never means an empty ledger.

The runner sets the comment and a constraint in the same creation statement. The constraint stops an older tool from inserting a row with a different current database. It cannot stop that tool from reading the wrong plan or taking a lock. Checked on ClickHouse 27.1.1.785 on 26 December 2026 with the [runner tests](../crates/housemartin/tests/integration/run/ledger_database.rs) and [command line tests](../crates/housemartin/tests/integration/command_line/server/user_database_password.rs).

### The ledger's database and table

The ledger's database is the one that the setting `ledger_database` names, unless the caller of the runner gives another name for it ([record 0053](adr/0053-the-caller-of-the-runner-can-name-the-ledgers-database.md)). A name that the caller gives follows [the rule of the setting](#the-settings-file). The runner checks it when it is given, before any request is sent, and refuses a name that breaks the rule with `bad-ledger-database`. A run then uses the given name for everything that it names by the ledger's database: the database that it asks for and creates, the tables `ledger` and `lock`, the query id of a statement, and the database that an error holds.

A ledger of its own is a lock of its own. Two runs with different ledger databases do not see each other's lock or each other's rows, so two such runs that change the same tables are not kept apart, and neither knows what the other applied. A run with another name than an earlier run on the same data finds an empty ledger, and its `up` would apply every migration again. So a caller gives a name only to runs that work on different data, such as tests that run side by side on one server.

After the binding check, the runner asks whether the ledger's database exists. With [a cluster named](#a-named-cluster) it does not ask.

```sql
SELECT count() FROM system.databases WHERE name = 'housemartin'
```

Only when the count is 0 does it send ``CREATE DATABASE IF NOT EXISTS `housemartin` ``. The reason is that a person may create the database first, for an account with no right to create one ([record 0042](adr/0042-the-ledger-is-created-on-first-use.md)). For a user with no `CREATE DATABASE` grant, `CREATE DATABASE IF NOT EXISTS` answers with code 497 also when the database exists.

The runner creates the table under the lock. This example uses `default` as the current database. The runner binds the current database and the JSON comment as string values.

```sql
CREATE TABLE IF NOT EXISTS `housemartin`.ledger (
    seq UInt64,
    at DateTime64(3, 'UTC') DEFAULT now64(3),
    kind LowCardinality(String),
    format UInt16,
    version UInt64,
    name String,
    section LowCardinality(String),
    position UInt32,
    text String,
    checksum String,
    down Array(String),
    ran Bool,
    error_code UInt32,
    message String,
    elapsed_ms UInt32,
    user LowCardinality(String) DEFAULT currentUser(),
    build LowCardinality(String),
    label String,
    CONSTRAINT housemartin_database CHECK currentDatabase() = 'default'
)
ENGINE = MergeTree
ORDER BY seq
SETTINGS non_replicated_deduplication_window = 10000
COMMENT '{"housemartin:database:v1":"default"}'
```

The window makes the server remember the [deduplication tokens](#what-is-read-and-written) of the last 10000 inserts ([record 0078](adr/0078-the-server-keeps-one-row-for-each-sequence-number.md)). A replicated table has 10000 by default, as `replicated_deduplication_window` (ClickHouse 26.11.20.21, 30 December 2026). The runner neither looks for the setting nor adds it to a table that was made without it. Such a ledger keeps working, but its server drops no repeated number, so a row that is [sent again](#what-is-read-and-written) after a lost answer can be stored twice.

The name of the database is always in backticks, or bound by the client, because a word such as `table` is a valid name for the setting.

On a ledger's database that already existed, these rights were checked to be enough for every request that a run sends for itself: `CREATE TABLE`, `DROP TABLE`, `SELECT` and `INSERT` on that database, `TABLE ENGINE ON MergeTree` and `TABLE ENGINE ON Null`. They were not removed one by one, so they may not be the smallest set. A user with only these rights also replaced the table of the lock, as [an unlock](#the-takeover) does, and read its comment from `system.tables` (checked on ClickHouse 27.1.1.785 on 23 December 2026). The statements of the migrations need rights of their own.

### The lock

The lock is a table named `lock` in the ledger's database. The table's existence is the lock ([record 0016](adr/0016-the-lock-is-a-table.md)). A run takes it with this statement, which has no `IF NOT EXISTS`, so that the server creates the table for one run only. With [a cluster named](#a-named-cluster), this statement, the takeover and the release say `ON CLUSTER`:

```sql
CREATE TABLE `housemartin`.lock (held UInt8) ENGINE = Null COMMENT '...'
```

The table needs one column, because a server refuses a `CREATE TABLE` with none. It uses the `Null` engine, which keeps nothing that is written to it, so the table never holds data. For a limited account this engine needs one more grant, `TABLE ENGINE ON Null`.

The comment says who holds the lock. It is one JSON object with exactly the keys `user`, `since`, `build` and `label`, each a string:

```json
{"user":"default","since":"2026-12-22 19:23:22.153","build":"myapp 1.4.2","label":""}
```

`user` is the database user and `since` is the server's clock in UTC when the lock was taken. The runner reads both before it creates the table, with `SELECT currentUser(), toString(now64(3, 'UTC'))`. `build` and `label` are those of the run.

When the `CREATE TABLE` fails, the runner reads the comment of the table `lock` from `system.tables`. If there is such a table, the run ends with `locked`, and its error holds the four values. Each is empty when the comment cannot be read as that object, which no run of this tool writes. If there is no such table, or it cannot be read, the run ends with `request-failed` and the server's answer to the `CREATE TABLE`.

A run reads the lock again before each row that it writes to the ledger and before it releases the lock ([record 0068](adr/0068-a-run-stops-when-its-lock-is-no-longer-its-own.md)), with the request of step 4 of [an unlock](#the-steps-of-an-unlock). The lock is still the run's own when the table `lock` is there and its comment holds the four values that this run wrote. When it is not, the run ends with `lock-lost`: it does not write that row or any row after it, it sends no further statement and it drops nothing. At the release this is the result only when the work of the run had succeeded. After work that failed, the first failure stays the error.

When the request of this read fails, the step that it guards fails. Before a row that is not the outcome of a statement the run ends with `request-failed`, and before a `started` row the statement is not sent. Before the row of an outcome it is `outcome-not-written`, with the error of the read as the reason. Before the release it is `lock-not-released`.

A run releases the lock with `DROP TABLE`, which it sends only when its read found the lock still its own. A failed drop is `lock-not-released`. A lock never expires by time ([record 0016](adr/0016-the-lock-is-a-table.md)): a person clears the lock of a dead run with [`unlock`](#unlock).

**Limits.** Between a read of the lock and the request that follows it nothing holds the lock, so a delayed writer can still send a row after its last check, and a late release can drop a lock that another run has taken since. The server [keeps one row for its number](#what-is-read-and-written), and the run whose row is not that one ends with `lock-lost`. Never retry an uncertain change of the lock.

### What is read and written

The ledger is read with one `SELECT` of [the eleven columns that a rule reads](#what-is-read), with no `ORDER BY`:

```sql
SELECT seq, kind, format, version, name, section, position, text, checksum, down, ran FROM `housemartin`.ledger
```

The next sequence number is 1 more than the highest `seq` read, or 1 when there is no row. The checks of the ledger prove that the numbers up to that one have no gap. Each row that the run writes takes the next number.

One row is written with one `INSERT`, with the request settings `async_insert=0`, `insert_deduplicate=1` and `insert_deduplication_token`, which is the row's `seq` as decimal text. It names every column but `at` and `user`, which get their defaults from the server. The server stores the first insert for a token and drops a later one, and answers both alike ([record 0078](adr/0078-the-server-keeps-one-row-for-each-sequence-number.md), ClickHouse 27.1.1.785, 31 December 2026). So after each insert the runner reads the rows with that number:

```sql
SELECT seq, kind, format, version, name, section, position, text, checksum, down, ran, error_code, message, elapsed_ms, build, label FROM `housemartin`.ledger WHERE seq = 2
```

The run goes on only when there is exactly one and it equals the row that was sent in each of those 16 columns. Otherwise it stops as it does when its [lock](#the-lock) is no longer its own, with `lock-lost`: after a `started` row the statement is not sent, and after an outcome row the error names the statement.

An insert that got no server error code back, such as one whose answer was lost, or that was answered with code 319, because the quorum of the write was not confirmed within `insert_quorum_timeout`, which the runner does not set, is sent again with the same token, 3 sends at most with no pause, and then the row is read. When no send got an answer and the read does not give the row, the run ends with the error of the insert. An insert that the server answered with any other error code, 286 included, is not sent again. A read that fails after an answered insert counts as a failure of the step, as a failed write does.

Every row that a run writes holds `seq`, `kind`, `format`, `build` and `label`. [The build](adr/0049-where-the-build-and-the-label-come-from.md) and the label come from the caller. The other columns that a row holds depend on its kind, and every column that is not listed holds the default of its type.

| Kind | Columns |
| --- | --- |
| `started` | `version`, `name`, `section`, `position`, `text` |
| `finished` | `version`, `name`, `section`, `position`, `elapsed_ms` |
| `unknown` | `version`, `name`, `section`, `position`, `error_code`, `message`, `elapsed_ms` |
| `applied` | `version`, `name`, `checksum`, `down` |
| `reverted` | `version`, `name` |
| `adopted` | `version`, `name`, `checksum`, `down` |
| `resolved` | `version`, `name`, `section`, `position`, `ran` |
| `unlocked` | `message` |
| `disposable`, `protected` | none |

`name` is the name of the migration as the plan holds it. On a `resolved` row it is the name as the state of the ledger holds it.

### The parse check

Before the first statement is sent, the server parses every statement of the plan and runs none of them ([record 0047](adr/0047-the-server-parses-every-statement-of-the-plan-before-a-run.md), [record 0051](adr/0051-the-runner-never-changes-the-query-size-limit.md)). The runner goes through the migrations in the order of the plan. For each one it checks the statements to send, in their order, and then, for an `up` or an `adopt`, every statement of the down that its `applied` or `adopted` row will store. For a `rebuild` the server parses every statement of both plans before the first one is sent.

The request is `EXPLAIN AST`, one space, and the text of the statement, whole. An answer with no error passes. When the server refuses the whole text with a nonzero [error code](#the-outcome-of-a-statement) and the statement has a [text without its data](#data-after-values), the runner sends `EXPLAIN AST`, one space and that text, and the statement passes if the server accepts it. The whole text goes first, because the cut can break a statement that only uses `VALUES` as a name: a server accepts `EXPLAIN AST GRANT INSERT ON values TO default` and refuses it when it is cut after `values`. A server accepts `EXPLAIN AST INSERT INTO t VALUES` and `EXPLAIN AST INSERT INTO t (id, s) VALUES`, and writes nothing.

If the final parse request receives a refusal with a nonzero error code, the run ends with `statement-not-parsed`. The error holds both answers when the check made two requests. A failure without an error code, including a lost connection or a missing response body, ends the check immediately with `request-failed`. Its text identifies the statement and includes the first refusal if the second request failed. Neither failure sends any migration statement for execution or writes a ledger row. The same holds for a dry run.

The server can refuse valid SQL because of the database user's limits. A stored down accepted by one user was refused with code 62 under `max_query_size=1024` ([preview test](../crates/housemartin/tests/integration/command_line/hint/statement.rs), ClickHouse 27.1.1.785, 29 December 2026). Check the SQL, limits and connection. A failed parse check alone gives no reason to change the target or record a resolution.

The runner keeps the caller's `max_query_size` setting. If the caller supplies none, the server's limit applies, 262144 bytes by default.

### Sending a statement

Each statement is sent in a request of its own, byte for byte as the plan holds it, with no session ([record 0044](adr/0044-a-statement-that-needs-a-session-is-refused.md)). Nothing in the text is read as a placeholder. The runner leaves any `SETTINGS` clause intact and sends the request settings in [record 0045](adr/0045-three-request-settings-go-with-every-statement.md) and [record 0074](adr/0074-the-runner-bypasses-the-query-cache.md).

| Request setting | Why |
| --- | --- |
| `wait_end_of_query=1` | The server answers only when the statement is over |
| `mutations_sync=2` | A statement that starts a mutation waits for it, and a mutation that fails makes the statement fail |
| `async_insert=0` | The data of an `INSERT` is written before the answer |
| `use_query_cache=0` | A `SELECT` bypasses the query cache unless the statement explicitly enables it |

The server lists the first one in `system.processes` under the name `http_wait_end_of_query`. With [a cluster named](#a-named-cluster), `distributed_ddl_task_timeout=-1` goes with each statement too.

The request also carries the query id `<ledger database>-<seq>`, where `<seq>` is the sequence number of the `started` row of the statement, so that a person can find the statement on the server ([record 0048](adr/0048-the-runner-sets-no-time-limit-and-gives-each-statement-a-query-id.md)). A later attempt gets a new `started` row and a different id. The id lets a person check the original query but cannot prevent a second attempt while it runs ([record 0072](adr/0072-recovery-after-an-interrupted-down.md)). The runner sets no time limit of its own and asks for no progress headers.

### The outcome of a statement

| What the request gives | Row | Columns |
| --- | --- | --- |
| An answer with no error | `finished` | |
| An error from the server | `unknown` | `error_code` and `message` |
| No answer, as when the connection is lost | `unknown` | `error_code` 0, and the client's error with its causes as `message` |

The `message` of an error from the server is its text, without the line feed at its end. The error code is read from the start of that text: `Code: `, a number that fits in 32 bits, then `.`. It is 0 when the text does not start that way.

`elapsed_ms` is the time that the runner measured around the request. A time that does not fit in the column is stored as the largest value of the column, 4294967295.

This version never writes `refused`, because [the refused list has no entry](adr/0046-the-refused-list-starts-empty.md). After an `unknown` row the run ends, no closing row is written, and the next `up`, `down`, `adopt` or `rebuild` is refused with `statement-waiting-for-a-person` until a person [resolves](#resolve) the statement. After the `unknown` row of a statement that failed, the runner reads the UUID of the ledger's table once, and `statement-failed` holds the [ledger revision](#the-ledger-revision) whose sequence number is that of the `unknown` row, or none when the table cannot be identified ([record 0077](adr/0077-a-failed-statement-can-be-resolved-where-it-failed.md)).

When the write of `started` is unconfirmed, the runner does not send the statement. When it cannot confirm the outcome row, it ends with `outcome-not-written` and reports what the statement request returned. Either row might have been written before the connection failed. Check the ledger and inspect the target. When [the lock](#the-lock) is no longer the run's own before the outcome write, the run ends with `lock-lost`, reports the statement and its answer, and leaves the `started` row without an outcome.

### The error kinds of a run

| Kind | When | The error holds |
| --- | --- | --- |
| `bad-ledger-database` | The name that the caller gave to the runner for the ledger's database breaks the rule of the setting. It comes when the name is given, before any run and before any request | the name as given |
| `server-not-answering` | The first request failed, with or without an answer | the request's error |
| `database-differs` | The current database differs from the name on the ledger | the ledger's database, the current database and the expected name |
| `ledger-not-bound` | The ledger exists but its binding is missing, hidden or unrecognized | the ledger's database and the current database |
| `cluster-not-named` | No cluster is named and the server is part of [a cluster](#a-named-cluster) with other servers | the clusters |
| `cluster-differs` | The ledger was made with a cluster named and none is named now, or the other way round | the ledger's database, the cluster that is named, and the engine of the ledger |
| `cluster-not-whole` | A run with a cluster named could not confirm that every server of the cluster answers | the cluster and the request's error |
| `request-failed` | A request on the ledger's database, ledger or lock failed, or a parse request failed without an error code | what the request was for, and its error |
| `locked` | The lock exists | the ledger's database, and `user`, `since`, `build` and `label` of the lock |
| `ledger-changed` | A resolution cannot verify the reviewed ledger identity and last sequence number. Check status and review the target again | none |
| `ledger-not-identified` | A down has migrations to revert but preparation found no visible, nonzero UUID for the ledger | the ledger's database |
| `down-changed` | A prepared down finds a different current database, ledger table, last sequence number or plan, including a plan now refused | no details |
| `lock-not-released` | The run finished its work but could not confirm release of the lock | the ledger's database, `user`, `since`, `build` and `label` of the run's own lock, and the request's error |
| `not-locked` | An unlock found no table of a lock that its user can see | the ledger's database |
| `lock-differs` | The lock is not the one that an unlock named | the ledger's database, and `user`, `since`, `build` and `label` of the lock |
| `unlock-not-recorded` | A step of an unlock failed after the takeover | the ledger's database, `user`, `since`, `build` and `label` of the cleared lock, and the error of the step |
| `statement-not-parsed` | The server refused the parse check with an error code | version, name, section, position, and the answers |
| `statement-failed` | A statement was sent and failed | version, name, section, position, query id, the request's error, and the ledger revision after its outcome row when the run could identify the ledger's table |
| `outcome-not-written` | The runner could not confirm the write of an outcome | version, name, section, position, query id, the statement's error if it failed, and the error of the write |
| `lock-lost` | A run read its lock before a row or before the release, and the table `lock` was gone or its comment did not hold the four values that the run wrote; or the ledger did not hold exactly the one row that the run had just sent under its number | the ledger's database; `user`, `since`, `build` and `label` of the run's own lock; the same four of the lock that was found, which can be the run's own when another writer wrote the row, or that none was found; and, when a statement was sent and has no outcome row, its version, name, section, position, query id and the statement's error if it failed |

The error of a request is an error code, read as above, and a text. When no answer came, the text includes the client's message followed by each of its causes, joined with `": "`. The [kinds of a ledger, of a plan and of a resolve](#error-kinds) reach the caller unchanged, with two exceptions. An unlock gives an error of the ledger inside `unlock-not-recorded`. A prepared down whose plan is refused under the lock gives `down-changed`. A run of `resolve` can end with `ledger-changed`, `cluster-not-named`, `cluster-differs`, `cluster-not-whole`, `server-not-answering`, `request-failed`, `database-differs`, `ledger-not-bound`, `locked`, `lock-not-released` or `lock-lost`. A run of `mark` can end with `cluster-not-named`, `cluster-differs`, `cluster-not-whole`, `server-not-answering`, `request-failed`, `database-differs`, `ledger-not-bound`, `locked`, `lock-not-released`, `lock-lost` or the kind of [a ledger](#the-checks-of-a-ledger) that the checks refuse. A run of `unlock` can end with `cluster-not-named`, `cluster-differs`, `cluster-not-whole`, `server-not-answering`, `request-failed`, `database-differs`, `ledger-not-bound`, `not-locked`, `lock-differs`, `unlock-not-recorded`, `lock-not-released` or `lock-lost`. A [status](#status) is not a run, and [its kinds](#the-kinds-that-a-status-can-end-with) are listed with it. A [history](#history) is not a run either, and it ends with the kinds of a status. A [dry run](#a-dry-run) is not a run either, and [its kinds](#the-kinds-that-a-dry-run-can-end-with) are listed with it. `bad-ledger-database` and `ledger-not-identified` come before a run starts.

Apart from `bad-ledger-database`, the kinds of a run have no case in the conformance suite, because a case holds no server, and each implementation tests those against a real server. The rule behind `bad-ledger-database` has its cases with the settings, in `read/`, and the check of a name that a caller gives needs no server.

## Resolve

Every failure of a statement that was sent is `unknown` ([record 0046](adr/0046-the-refused-list-starts-empty.md)), and no `up`, `down`, `adopt` or `rebuild` runs until a person says whether the statement ran ([record 0010](adr/0010-after-a-failure.md), [record 0035](adr/0035-a-statement-leaves-a-row-before-it-is-sent-and-a-row-for-its-outcome.md)). A *resolve* records that word as one row. The word is the *resolution*: the statement ran, or it did not run.

### Which statement can be resolved

An implementation is given [the state of a ledger](#the-state-of-a-ledger) and the three values that name a statement: the version of its migration, its section and its position. It returns the name of that migration as the state holds it, or the error `statement-not-resolvable`. The resolution is not given, because the rule is the same for both resolutions.

A statement can be resolved when one of these holds:

- **(a)** The attempt of the migration holds a statement with that section and position, whatever its state. So a person can say what happened to a statement that is waiting, or record that a finished one was undone by hand ([record 0037](adr/0037-a-migration-that-stopped-partway.md)).
- **(b)** The section is `down`, the migration is applied, and the position is one of its stored down, from 1 to the number of its statements. So a person who reverted by hand a statement that the server will not run can record that it ran ([record 0037](adr/0037-a-migration-that-stopped-partway.md)).

Nothing else can be resolved:

- a statement of a migration that the ledger does not hold,
- a statement of an up that was never started,
- a position beyond the stored down, when the attempt holds no such statement,
- a statement of a down of a migration that is not applied and has no such statement in its attempt,
- version 0 or position 0, which name no statement.

A resolve is not refused because a statement waits for a person or because a migration stopped partway, because it is the way out of both.

The rule checks nothing else. Rule (a) does not ask whether the migration is applied or pending and does not look at the state of the statement. A row from before the attempt does not count. Rule (b) is the only way this tool writes a `resolved` row with no `started` row before it.

The error holds the three values as they were given. The errors `statement-waiting-for-a-person`, `statement-failed` and `outcome-not-written`, and `lock-lost` when it holds a statement, each give the version, the section and the position of their statement, which together identify the statement within the reviewed ledger. `statement-not-parsed` identifies the statement too, but a parse check creates no attempt. Rule (b) remains available to record work already done independently of the check.

### The ledger revision

The revision is the visible nonzero UUID of the ledger table in [system.tables](https://clickhouse.com/docs/reference/system-tables/tables), a colon and its last checked sequence number, 0 for an empty table. The runner checks the current database and UUID as for [a prepared down](#a-prepared-down). The UUID has 8, 4, 4, 4 and 12 hexadecimal digits separated by hyphens. The sequence number is an unsigned decimal integer up to 18446744073709551615. Keep this value from the review. Refreshing it automatically could apply an old decision to a later attempt. A revision comes from a status, from a history, or from the error `statement-failed` of the run that wrote the outcome row.

### The steps of a resolve

A person reviews [status](#status), checks that the run and its queries have stopped and inspects the target. Keep that ledger revision with the version, section, position and decision ([record 0075](adr/0075-resolve-only-the-reviewed-ledger.md)). Use the same target and settings. A lost answer can hide a successful write. A status that already shows a confirmed outcome calls for no resolution of that failure. After a `statement-failed` that holds a revision, that revision stands for the review of the ledger; the person still inspects the target.

1. Read the current database with `SELECT currentDatabase()`, make the checks of [a named cluster](#a-named-cluster) and check [the database binding](#the-database-binding). Verify the reviewed ledger UUID before taking the lock. Create no database or ledger, except as [a named cluster](#a-named-cluster) says.
2. Take [the lock](#the-lock).
3. Read the ledger and check its binding and rows as in a status. Verify the same ledger UUID across this read and the same last sequence number as in the review.
4. Ask [the rule](#which-statement-can-be-resolved) whether the statement can be resolved.
5. Write [one row](#the-row) `resolved` with the next sequence number.
6. Release the lock.

The run checks its own lock before writing and before releasing. On failure it stops and attempts release as an `up` does. A crash or a lost reply can leave a lock or an unconfirmed write. Inspect status and the target again. A missing identity, a failed UUID lookup, a replacement table or any intervening row gives `ledger-changed` and writes no resolution. A binding or ledger error still ends the command. A resolve sends no migration statement and performs no parse check.

### The row

A resolve writes one row ([record 0035](adr/0035-a-statement-leaves-a-row-before-it-is-sent-and-a-row-for-its-outcome.md), [record 0041](adr/0041-the-columns-and-the-sort-order-of-the-ledger.md)):

| Column | Holds |
| --- | --- |
| `seq` | the next sequence number |
| `kind` | `resolved` |
| `format` | the format version of the source's settings |
| `version` | the migration's version |
| `name` | the migration's name, as the state of the ledger holds it |
| `section` | the section of the statement |
| `position` | the position of the statement |
| `ran` | `true` when the person says that the statement ran, `false` when it did not run |
| `build`, `label` | [those of the run](#what-is-read-and-written) |

Every other column holds the default of its type. The server fills in `at` and `user`.

### After a resolve

The next `up`, `down` or `rebuild` reads the row as the latest one of its statement ([the state of a ledger](#the-state-of-a-ledger)). A statement resolved as ran is done, and [the plan](#the-plan) leaves it out. A statement resolved as not run is to send again. The [example of a ledger](#the-state-of-a-ledger) and [of a plan](#an-example-of-a-plan) show the second case, with a fifth row. When a statement of the stored down of an applied migration is resolved as ran, the migration is partly reverted, so an `up` is refused with `migration-partly-reverted` until a `down` or a `rebuild` finishes it.

## Unlock

A run that dies or is dropped can leave its lock. While the lock remains, later runs are refused with `locked`. An *unlock* clears such a lock on a person's word and records that it did ([record 0016](adr/0016-the-lock-is-a-table.md), [record 0040](adr/0040-the-ledger-also-records-what-was-done-to-the-target.md)).

**A person makes sure first that the run and all its requests have stopped.** An unlock cannot check it, so a program never runs one by itself after `locked`. When the run of the lock is alive after all, it ends with `lock-lost` at its next read of [the lock](#the-lock) ([record 0068](adr/0068-a-run-stops-when-its-lock-is-no-longer-its-own.md)), and a statement that it had sent goes on on the server. That does not make it safe to clear the lock of a live run: between its last read and the write that follows it nothing holds the lock, so the two runs can still write to the ledger at once. The server then stores the first of two rows with one sequence number: the live run ends with `lock-lost`, or the unlock ends with `unlock-not-recorded` when the run's row came first ([record 0078](adr/0078-the-server-keeps-one-row-for-each-sequence-number.md)).

### Naming the lock

An implementation is given the four values of the lock to clear: `user`, `since`, `build` and `label`, as the errors `locked`, `lock-differs` and `lock-not-released` give them. It clears the lock only when the comment of [the lock](#the-lock) holds these four strings, each the same as the one given. So a lock that a newer run took since the error is not cleared by mistake.

### The steps of an unlock

1. Read the current database with `SELECT currentDatabase()`, make the checks of [a named cluster](#a-named-cluster) and check [the database binding](#the-database-binding).
2. Read the database user and the server's time for the lock of this run, as [the lock](#the-lock) says.
3. Check the database binding again, then check read access as described below.
4. Read what the lock says:

   ```sql
   SELECT comment FROM system.tables WHERE database = 'housemartin' AND name = 'lock'
   ```

5. With no such table, end with `not-locked`. Nothing is created, not even the ledger's database.
6. When the four values differ from those that were given, end with `lock-differs`. Nothing is changed.
7. [Take the lock over](#the-takeover), with a comment that holds the four values of this run. The run now holds the lock.
8. Create the table `ledger` if it is missing.
9. [Read the whole ledger](#what-is-read-and-written), check its database binding under the lock, then [check its rows](#the-checks-of-a-ledger).
10. Write [one row](#the-row-of-an-unlock) `unlocked` with the next sequence number.
11. Release the lock.

The unlock reads [its own lock](#the-lock) before step 10 and before step 11, as every run does.

No statement of a migration is sent, and there is no parse check. The source is used for its settings only.

If the server hides the ledger from `system.tables` and denies a direct read, step 1 gives `request-failed`. If step 1 succeeds and the server hides the lock, step 5 gives `not-locked`. With `SELECT` on the ledger's database the user reads the lock comment (checked on ClickHouse 27.1.1.785 on 23 December 2026).

Seeing the binding does not prove that the user can read the rows. Step 3 sends [the ledger read](#what-is-read-and-written) with `LIMIT 0` directly to the ledger. Only success or a missing table or database (60 or 81) permits takeover. A user with visible metadata but no `SELECT` on the ledger, or only access to `seq`, gets `request-failed` with code 497. The original lock stays. Checked on ClickHouse 27.1.1.785 on 30 December 2026 in the [unlock tests](../crates/housemartin/tests/integration/run/unlock.rs).

### The takeover

The takeover is one statement:

```sql
REPLACE TABLE `housemartin`.lock (held UInt8) ENGINE = Null COMMENT '...'
```

These facts were checked against ClickHouse 27.1.1.785 on 23 December 2026, on a server with its default configuration:

- `CREATE DATABASE IF NOT EXISTS` made a database of the engine `Atomic`. In it, with a table `lock` there, the statement succeeded, and `system.tables` then showed the new comment and another `uuid`: it is a new table.
- With no table `lock`, the statement answered with code 60 and created nothing. So an unlock never takes a lock where there is none, and this is why it sends `REPLACE TABLE` and not `CREATE OR REPLACE TABLE`, which creates the table when there is none.
- No request found the target without a lock during a takeover. While one connection sent 300 of these statements one after another, four others sent `CREATE TABLE` for the lock in a loop, and all 911 requests were refused with code 57. A sixth connection read `system.tables` 304 times and found the table `lock` each time.
- In a database of the engine `Memory`, the statement answered with code 80 and left the lock as it was.

**Known limit.** Between step 4 and step 7 nothing holds the lock. When the named lock is released in that time and a new run takes the lock, or two people clear one stale lock at once, the takeover replaces the lock of a live run. That run ends with an error when it finds this out, so two unlocks at once can both end with an error although the lock is cleared. And when the server carries out the takeover and its answer is lost, the unlock ends with `request-failed`, although the named lock is gone: the lock of the unlock stays, no row is written, and the next run reports `locked` with the four values of the unlock.

### The row of an unlock

| Column | Holds |
| --- | --- |
| `seq` | the next sequence number |
| `kind` | `unlocked` |
| `format` | the format version of the source's settings |
| `version` | 0, because the row is about the target ([record 0040](adr/0040-the-ledger-also-records-what-was-done-to-the-target.md)) |
| `message` | what the cleared lock said: the comment of its table, as it was read |
| `build`, `label` | [those of the run](#what-is-read-and-written) that clears the lock |

Every other column holds the default of its type. The server fills in `at` and `user`.

### When a step of an unlock fails

A failure in steps 1 to 6 changes nothing. A failure of the takeover is `request-failed`, and the known limit above says what it can leave.

A failure in steps 8 to 10 ends the unlock with `unlock-not-recorded`, which holds that failure. The run tries to release its own lock if it still holds it. The lock that was named is gone, and the row may be missing. A second unlock would not find that lock, and it no longer stops an `up`, a `down`, an `adopt` or a `rebuild`. If release also fails, the first error stands. A lost answer can hide a row that was written or a release that succeeded, so check `status` and the ledger.

When the row is written but the runner cannot confirm the release, the error is `lock-not-released`. When the row is written and the read of the lock before the release finds another lock or none, the error is `lock-lost`. Never repeat the unlock automatically.

### After an unlock

The lock no longer stops an `up`, a `down`, an `adopt` or a `rebuild`. The row [changes no migration](#the-state-of-a-ledger), so a statement that was waiting for a person when the run died still waits, and no `up`, `down`, `adopt` or `rebuild` runs until a person [resolves](#resolve) it.

## Mark

A *mark* says whether the data of a target may be destroyed: the target is **disposable** or **protected** ([record 0083](adr/0083-the-mark-of-a-disposable-target-is-a-row-of-the-ledger.md)). [The state of a ledger](#the-state-of-a-ledger) says which. The command that sets it is `mark`, and it is a [run](#a-run) of these steps:

1. Take steps 1 to 3 of [a run](#the-steps-of-a-run). So on a target with no ledger they create the ledger's database and the table `ledger`.
2. When the state already says what was asked, write nothing. This holds for `protected` on a target that was never marked.
3. Otherwise write [one row](#the-row-of-a-mark) with the next sequence number.
4. Release the lock.

There is no plan and no parse check, and no statement of a migration is sent. The source is used for its settings only. The lock keeps two marks apart.

### The row of a mark

| Column | Holds |
| --- | --- |
| `seq` | the next sequence number |
| `kind` | `disposable` or `protected` |
| `format` | the format version of the source's settings |
| `version` | 0, because the row is about the target ([record 0040](adr/0040-the-ledger-also-records-what-was-done-to-the-target.md)) |
| `build`, `label` | [those of the run](#what-is-read-and-written) that marks the target |

Every other column holds the default of its type. The server fills in `at` and `user`.

## Status

A *status* is a look at a target: what is applied, what stopped partway, which statement waits for a person, what is pending and who holds the lock ([record 0054](adr/0054-status-reads-a-target-and-changes-nothing.md)). A person takes one before an `up`, after `locked` and when a statement waits. It changes nothing, and it is not a [run](#a-run): it takes no lock. Except where dated separately, the facts about a server in this part were checked against ClickHouse 27.1.1.785 on 23 December 2026.

### The steps of a status

A status takes these steps in this order, on [the ledger's database](#the-ledgers-database-and-table) in use.

1. Read the current database with `SELECT currentDatabase()` and keep it for this status. Check [how the ledger is kept](#a-named-cluster).
2. Read what the lock says, with the request of step 4 of [an unlock](#the-steps-of-an-unlock). A table `lock` that the request shows gives the holder, and its comment is read as [the lock](#the-lock) says.
3. Only when step 2 showed no table, read the table of the lock itself:

   ```sql
   SELECT held FROM `housemartin`.lock LIMIT 0
   ```

   A success, code 81 (no such database) and code 60 (no such table) leave the result at "no lock". The read of step 2 stands, also when a lock was taken between the two reads. Any other error ends the status with `request-failed`.
4. Read the current database and visible nonzero ledger UUID. Read the whole ledger with the `SELECT` of [what is read and written](#what-is-read-and-written), sent to the table directly. Code 81 and code 60 from that read mean [a ledger with no row](#a-target-with-no-ledger). On success check [the database binding](#the-database-binding), then [the rows](#the-checks-of-a-ledger).
5. If an identity was visible at step 4, read it again. Offer a revision only for the same verified identity on both sides of the checked rows. A failed UUID lookup leaves the revision unavailable. The checks of the binding and rows remain mandatory.
6. Make [the plan](#the-plan) of `up`, with no `--to`, from the source and [the state of the ledger](#the-state-of-a-ledger).
7. Make [the listing](#the-listing) from the same two.

A status creates nothing, takes no lock and writes no row. A lock that is held does not refuse it.

### What a status returns

- The name of the ledger's database in use.
- The four values of the holder of the lock, or that no lock was seen.
- The state of the ledger, which says whether the target is disposable, and its [revision](#the-ledger-revision) when available.
- The plan of that `up`, or the error that refuses it. The error is part of what is returned. It is not the error of the status.
- The listing.

The plan compares the source with the ledger only. An `up` is still refused with `locked` while the lock is held, and it still makes [the parse check](#the-parse-check), which a status does not.

An applied migration whose file is not in the source is always in the state, with the name that the ledger holds. When the plan is made, its version is also in what the plan calls ahead ([record 0050](adr/0050-an-applied-migration-whose-file-is-not-in-the-source.md)). When the plan is refused, the status holds the first problem in [the order of the checks of a plan](#the-order-of-the-checks-of-a-plan) and no plan. The listing still holds every migration and every reason.

### A target with no ledger

A command that only reads creates nothing ([record 0042](adr/0042-the-ledger-is-created-on-first-use.md)). So on a target with no ledger's database, or with no table `ledger` in it, step 4 reads a ledger with no row: no migration is applied, and every migration of the source is pending. Every other error of that read ends the status with `request-failed`.

What the server answered to the read of the ledger and to the read of the lock's comment:

| Target | Database user | Read of the ledger | Read of the lock's comment |
| --- | --- | --- | --- |
| no ledger's database | `default`, or a user with no grant | code 81 | no row |
| database with no table | `default`, or a user with no grant | code 60 | no row |
| ledger and lock | a user with no grant | code 497 | no row, although the lock is there |

With the request setting `enable_analyzer=0` the read of the ledger answered with the same three codes.

For a user that may not read the table `lock`, one with no grant or with `SELECT` on the table `ledger` only, the read of step 3 answered with code 81 when there was no database, code 60 when there was no table `lock`, and code 497 when the lock was there.

### What a status needs, and what it cannot see

Grant `SELECT` on `ledger` and `lock` or on the whole ledger database. With `SELECT` on `ledger` alone, a status works while there is no lock. A grant of `SELECT` on the table `lock` can be given while there is no such table. The user then saw the comment each time the lock was there: after it was taken, after it was released and taken again, and after [a takeover](#the-takeover). So a person grants it once.

A ledger that the user may not read is `request-failed` with the server's text, which names the missing grant, and never an empty ledger. A lock that the user may not see is the same error, and never "no lock".

**The limit that remains.** A status trusts the server's answer that there is no such table. A server that gave that answer for a table that its user may not read would make a status say that there is no lock, or that nothing is applied. ClickHouse 27.1.1.785 answers with code 497 there.

**A status is a look, and it can be out of date.** The lock and ledger are read separately in that order, so a run that is alive can show a statement as started, and so as waiting for a person, while that statement is running. When a status shows a holder of the lock and a statement that waits, the run of the lock may be alive and the statement may be running now: do not resolve it and do not unlock. Wait and look again, or make sure that the run is dead. When a status shows no holder, a run may still be alive too. A run can take the lock after the lock was read, and its `started` row can then be in the ledger that is read next. So look again before a `resolve`.

A [resolve](#resolve) takes the revision seen in this status and compares it again under the lock. If a run finished a waiting statement in the meantime, its outcome row invalidates the old resolution even if another attempt now waits in the same place. An [unlock](#unlock) compares all four values again. A changed holder gives `lock-differs`, a missing lock `not-locked`.

The revision assumes an append-only ledger and writers that respect the lock. It cannot detect a change to the target outside the ledger, a rewrite of rows in place or the restoration of a table under its old UUID and sequence number. Keep writers stopped during ledger maintenance. Use fresh identities after a restore and repeat the target inspection.

### The kinds that a status can end with

A status ends with `server-not-answering`, `cluster-not-named`, `cluster-differs`, `request-failed`, `database-differs`, `ledger-not-bound`, or the kind of [a ledger](#the-checks-of-a-ledger) that the checks refuse. It never ends with a kind of a plan.

## History

A *history* is a look at every row of the ledger in the order of the sequence numbers ([record 0076](adr/0076-read-the-recorded-attempts.md)). It takes steps 1 to 5 of [a status](#the-steps-of-a-status): the current database, the lock, the identity of the ledger and its rows, then the check of the binding and of the rows, then the identity again for the revision. Its read in step 4 takes every column, sorted by `seq`, and it makes no plan and no listing. The query cache is off, as for every command.

A history creates nothing, takes no lock, makes no plan and sends no statement of a migration, not even for the parse check. A target with no ledger gives no rows.

A history returns the current database, the name of the ledger's database, the holder of the lock or that no lock was seen, [the revision](#the-ledger-revision) as in a status, and every row.

It needs [the grants of a status](#what-a-status-needs-and-what-it-cannot-see) and `SELECT` on every column of `ledger`. With the eleven rule columns alone the read ends with `request-failed`, code 497 (checked on ClickHouse 27.1.1.785 on 30 December 2026 in the [history tests of the command line](../crates/housemartin/tests/integration/command_line/history.rs)). A history ends with [the kinds that a status can end with](#the-kinds-that-a-status-can-end-with).

Each `started` row has the [query id](#sending-a-statement) of its statement, `<ledger database>-<seq>`, made from the sequence number of that row. The outcome of a start is missing unless the very next row is `finished`, `refused` or `unknown` at the same version, section and position. An `unknown` is an outcome. A start with no outcome says nothing about whether the statement took effect.

## A prepared down

A caller who wants confirmation prepares a down ([record 0070](adr/0070-confirm-only-the-prepared-down.md)). Preparation follows [the steps of a dry run](#the-steps-of-a-dry-run), with one extra read after the server answers and before reading the ledger. It reads `currentDatabase()` and the `uuid` of the table named `ledger` in the ledger's database from [system.tables](https://clickhouse.com/docs/reference/system-tables/tables). Checked on ClickHouse 27.1.1.785 on 26 December 2026 with the [runner tests](../crates/housemartin/tests/integration/run/down.rs).

The caller receives the plan to show. Preparation takes no lock and changes nothing. The [errors of a dry run](#the-kinds-that-a-dry-run-can-end-with) apply. A failed extra read gives `request-failed`. When there are migrations to revert, a missing or zero UUID gives `ledger-not-identified`. An empty plan starts no run, even if another run applies migrations afterward.

Confirmation is good once on the runner that prepared the down. It starts [a run](#the-steps-of-a-run). Before any change, the runner compares the current database and ledger UUID with the preparation. A different database, a missing ledger or a different UUID gives `down-changed` before the binding check. Under the lock, before the parse check, the runner compares the current database name, ledger UUID, last sequence number of the checked ledger and whole plan with those of the preparation. The plan includes every migration's version, name, statements with their positions and exact text, and closing row. Any difference, including a plan now refused, gives `down-changed`. The run sends no migration statement and writes no ledger row. The caller must prepare the down again for a new confirmation.

## A dry run

A *dry run* shows what an `up`, a `down` or an `adopt` would do on a target, and changes nothing ([record 0057](adr/0057-a-dry-run-returns-the-plan-and-changes-nothing.md)). It takes the [command](#the-commands) that the real one takes, and it returns the plan, or the error that would end the command before its first statement. It is not a [run](#a-run): it takes no lock. Except where dated separately, the facts about a server in this part were checked against ClickHouse 27.1.1.785 on 23 December 2026.

### The steps of a dry run

A dry run takes these steps in this order, on [the ledger's database](#the-ledgers-database-and-table) in use, and ends at the first that fails.

1. Read the current database with `SELECT currentDatabase()` and keep it for this dry run. Check [how the ledger is kept](#a-named-cluster).
2. Read the whole ledger and check its binding and rows as in step 4 of [a status](#the-steps-of-a-status).
3. Make [the plan](#the-plan) of the command: from the source and [the state of the ledger](#the-state-of-a-ledger) for an `up` or an `adopt`, and from the state alone for a `down`.
4. Make [the parse check](#the-parse-check) of the plan, as step 5 of [a run](#the-steps-of-a-run) makes it. A dry run of an `adopt` makes the same parse check as the `adopt`: of each down that would be stored.

A dry run creates no database and no table, takes no lock, writes no row and sends no statement of a migration. It adds no request: each one that it sends is one that a run or a status sends too.

A dry run does not look at the lock. A lock that is held does not refuse it, and it does not say whether one is held. So the command itself can still end with `locked`, and a [status](#status) shows the holder.

### What a dry run returns

The plan that the command would carry out, as [what a plan holds](#what-a-plan-holds) says, and no text. A plan with no migration means that the command has nothing to do.

A dry run is a look, and it can be out of date. The command takes the lock, reads the ledger again and makes the plan and the parse check again. While a run is alive, the ledger can hold a `started` row with no outcome, and a dry run then ends with `statement-waiting-for-a-person` while that statement is running. A dry run shows no holder of the lock. So before a [resolve](#resolve), a person looks with a status for a holder of the lock, makes sure that no run is alive and the query has stopped, and checks the target. [What a status cannot see](#what-a-status-needs-and-what-it-cannot-see) says more.

A plan from a dry run does not promise that the command succeeds. A statement that passes [the parse check](#the-parse-check) can still fail when it runs, for example one that names a table that does not exist. And a dry run does not check that the database user has the rights that the command needs, for [the ledger and the lock](#the-ledgers-database-and-table) or for the statements of the migrations. So the command can still end with `request-failed` or with `statement-failed`.

### What a dry run needs

The database user needs `SELECT` on the table `ledger` of the ledger's database, or on that database, and nothing when there is no ledger. A ledger that the user may not read is `request-failed` with the server's text, and never an empty ledger. The parse check needs no right: a user with no grant got an answer with no error to `EXPLAIN AST` of a `CREATE TABLE`, of a `DROP TABLE` and of an `INSERT`. The command itself needs more, the rights of a run, which a dry run does not check.

### The kinds that a dry run can end with

A dry run ends with one of [the kinds of a status](#the-kinds-that-a-status-can-end-with), the kind of [a plan that is refused](#the-refusals-of-a-plan), or `statement-not-parsed`. A parse request that fails without a server error code gives `request-failed`, as it does in a run. Each holds what it holds for [a run](#the-error-kinds-of-a-run). It never ends with `locked`, `lock-not-released`, `statement-failed`, `outcome-not-written` or `lock-lost`, because it takes no lock and sends no statement of a migration. Like the kinds of a run, a dry run has no case in the conformance suite, because a case holds no server. The plan that it returns has its cases in `plan/`.

## The command line

The *command line* is the commands that a person types, with their options, what each prints and its exit status. Two programs have it, and they are one implementation ([record 0009](adr/0009-the-command-set-from-one-line.md), [record 0058](adr/0058-the-first-build-of-the-command-line.md), [record 0059](adr/0059-the-command-line-is-a-feature-and-one-macro.md), [record 0060](adr/0060-how-the-command-line-is-told-its-server.md), [record 0061](adr/0061-what-status-prints.md), [record 0062](adr/0062-up-and-down-on-the-command-line.md), [record 0063](adr/0063-how-resolve-is-typed.md), [record 0064](adr/0064-unlock-on-the-command-line.md), [record 0065](adr/0065-the-command-line-writes-the-hint.md), [record 0066](adr/0066-an-address-whose-query-holds-more-than-a-database-is-refused.md)):

- The *standalone tool*, the binary `housemartin`, which reads its source from a folder.
- A program with a built-in source, which gets the commands from one line of its own code.

### The commands

| Command | In the standalone tool | In a program with a built-in source | Needs a server |
| --- | --- | --- | --- |
| `new "<name>"` | yes | no | no |
| `check` | yes | yes | no |
| `status` | yes | yes | yes |
| `history` | yes | yes | yes |
| `up` | yes | yes | yes |
| `down` | yes | yes | yes |
| `adopt` | yes | yes | yes |
| `rebuild` | yes | yes | yes |
| `resolve` | yes | yes | yes |
| `unlock` | yes | yes | yes |
| `mark` | yes | yes | yes |

A program with a built-in source has no `new`, because `new` writes a file into a source folder and its source is inside the program. There is no `help` command.

### The options

- `--source <folder>`, in the standalone tool only, names the source folder. It may stand before or after the command. A relative path is taken from the folder that the tool runs in. Without the option the folder is `migrations`.
- `--help` or `-h` describes the program, or a command when it follows one.
- `--version` or `-V` prints the [build](adr/0049-where-the-build-and-the-label-come-from.md) and a line end: for the standalone tool its name and version, such as `housemartin 0.0.0`, and for a program with a built-in source that program's package name and version. A command does not take it: `check --version` is wrong usage.

### The options that name the server

A command that needs a server takes these options, in both programs. They stand after the command.

| Option | Variable | When neither is given |
| --- | --- | --- |
| `--url <address>` | `HOUSEMARTIN_URL` | `http://localhost:8123` |
| `--user <name>` | `HOUSEMARTIN_USER` | no user is named |
| `--database <name>` | `HOUSEMARTIN_DATABASE` | no database is named |
| `--cluster <name>` | `HOUSEMARTIN_CLUSTER` | no [cluster](#a-named-cluster) is named |

A flag wins over its variable. A variable that is set to the empty text is used as it is, except that an empty cluster name, from the variable or the option, is no name. A variable that the command reads and whose value is not UTF-8 is refused with `variable-not-utf8`.

The **password** is never a flag. It is the variable `HOUSEMARTIN_PASSWORD`, or with `--ask-password` the answer to a question on the terminal, which does not show what is typed, and then the variable is not read. `--ask-password` when standard input is not a terminal is refused with `not-a-terminal`.

The **address** starts with `http://` or `https://`, in lowercase. An address with another scheme is refused with `unsupported-scheme`.

The query of an address is everything after its first `?`, up to the next `#`, and it is split at `&` into *parameters*. The name of a parameter is what stands before its first `=`. A `?` that stands behind a `#` counts too, on the safe side, so `http://host/#a?b=1` is refused, but the client reads nothing behind a `#`, so a `database` there, as in `http://host/#?database=x`, is accepted and names no database (checked with the crate `clickhouse` 0.15.3 on 24 December 2026).

An address is refused with `credentials-in-address` when it holds an `@` anywhere (one that belongs in a path or in a query is written `%40`), or a parameter whose name, after its percent escapes are read, is `user` or `password` in any ASCII letter case: the HTTP interface of the server reads both from the query, it reads the percent escapes of a name before it compares the name, and it takes both names in any letter case when it authenticates (checked on ClickHouse 27.1.1.785 on 23 December 2026: `?p%61ssword=wrong`, `?PASSWORD=wrong` and `?Password=wrong` were answered with code 194, the password is incorrect, and `?USER=nobody_here` and `?%55SER=nobody_here` with code 516 for the user `nobody_here`). A percent escape is a `%` with two hex digits behind it, in either letter case, and it stands for one byte. A `%` in a name with anything else behind it stays as it was typed; the server refuses such a request with code 36 (checked on the same version on the same day). This check also guards what stays in the history of a shell.

The only parameter that an address may hold is `database`, and `--database` or its variable wins over it. A parameter is accepted when its name, after its percent escapes are read, is `database` in lowercase, with any value or with none, and an empty parameter is accepted too, as in a `&` at the end. An address with any other parameter is refused with `parameter-in-address`. The error names each such parameter by its name as it was typed, in the order typed, and holds no value, because a value can be a secret. The client reads the percent escapes of a name and then takes `database` in lowercase only; an empty value names no database; and of several values the client takes the last one that is not empty, where the server itself would take the last one (checked with the crate `clickhouse` 0.15.3 and on ClickHouse 27.1.1.785 on 24 December 2026). The command prints the database when one was named. The [binding check](#the-database-binding) always uses the name returned by the server, including a user’s default.

The reason for the refusal is that the command line sends no other part of the query of an address to the server, because the client builds the query of each request anew (the crate `clickhouse` 0.15.3, its `src/query.rs` and `src/insert_formatted.rs`, read on 23 December 2026). So a setting that is typed in the address would have no effect: before this rule, on ClickHouse 27.1.1.785 on 23 December 2026, a `status` whose address held `?max_execution_time=abc` ended with status 0, where the same query sent to the server by hand was answered with code 72.

The checks of an address run in this order: `credentials-in-address`, then `parameter-in-address`, then the scheme. The first comes first so that no other message names a part of an address that holds a password. The second comes before the third because `unsupported-scheme` repeats the whole address, and a value in a query can be a secret. So no command prints back an address whose query holds more than a database.

An `https://` address is spoken to over TLS with the root certificates of the system. The variables `SSL_CERT_FILE` and `SSL_CERT_DIR` name certificates to use in place of the system's (`rustls-native-certs` 0.8.5, read on 23 December 2026). When no certificate can be used, the command ends with `no-root-certificates`. An `http://` address needs none.

No test of this repository covers a run over HTTPS that succeeds, because its test server has no certificate. A test covers the failure: an `https://` address of a server that speaks plain HTTP ends with `server-not-answering`, and the message holds the error of the TLS library. One `status` over HTTPS that succeeded was made by hand on 23 December 2026, on macOS 27.2.1 with ClickHouse 27.1.1.785, `clickhouse` 0.15.3, `rustls` 0.23.49 and `rustls-native-certs` 0.8.5, with `SSL_CERT_FILE` naming the certificate of the throwaway authority that had signed the server's.

All of these refusals come before any request is sent.

### `status`

`status` takes [a status](#status) of the target with the source, prints it and changes nothing. The exit status is 0 whenever the status was read, also when an `up` would be refused.

#### The text

The text is for people and is not part of the format. It holds, in this order: the address; the database and the cluster, when named; the name of the ledger's database; its revision or `unavailable`; who holds the lock, or that no lock was seen; for a target that is disposable, a line that says so; one line for each entry of [the listing](#the-listing) with its version, name and state, a mark when it has no file and a mark when it is ahead, and under it each of its reasons; and what an `up` would do now. A lock that is held and a statement that waits for a person each have their [hint](#the-hint) under them.

#### The JSON

With `--json`, `status` prints one JSON object and a line end, and nothing else on standard output. Its keys and fixed words are part of the format. A key is always there, and a value that is absent is `null`. A reader must ignore a key that it does not know, so that a later version can add one.

| Key | Value |
| --- | --- |
| `server` | object with `url`, the address in use, written as it was given, `database`, the database that the option, its variable or the address names, or `null`, and `cluster`, the cluster that is named, or `null` |
| `ledger_database` | text |
| `revision` | [Ledger revision](#the-ledger-revision) as text or `null` when absent or unverifiable |
| `lock` | `null`, or an object with `user`, `since`, `build` and `label` |
| `disposable` | `true` when the target is disposable, otherwise `false` |
| `migrations` | array with one object for each entry of the listing, in its order: `version` (number), `name`, `file` (text or `null`), `state` (`applied`, `partly-reverted`, `partly-applied` or `pending`), `reasons` (array) and `ahead` (`true` or `false`) |
| a reason | object with `kind`, the details of that kind with the names of [the error kinds](#error-kinds), and `message`; a `section` is `up` or `down` |
| `up` | object with `outcome`: `apply` with `count`, `nothing-to-do`, or `refused` with `reason`, a reason |

`up` compares the source with the ledger only. An `up` is still refused with `locked` while the lock is held, so a program must also read `lock`. A status that cannot be read prints no object: it gives its error as [every error](#output-and-exit-status) does.

### `history`

`history` takes [a history](#history) of the target, prints it and changes nothing. It reads the source as every command does. The exit status is 0 whenever the history was read, also when it holds no row, when the lock is held and when the revision is not available. A history that cannot be read prints nothing on standard output: it gives its error as [every error](#output-and-exit-status) does.

Neither the text nor the JSON shows the text of a statement, a stored down or a message, unless `--details` is given. **Treat the output with `--details` as sensitive**: a statement, a message of the server and what a cleared lock said can hold data. Both forms always show the name of each migration and the user, the build and the label of each row.

The text is for people and is not part of the format. It holds, in this order: the address; the database and the cluster, when named; the current database; the name of the ledger's database; its revision or `unavailable`; who holds the lock, or that no lock was seen; a caution; and one line for each row. Every value that is free text is quoted and its control characters are escaped, so that a row is always one line.

With `--json`, `history` prints one JSON object and a line end, and nothing else on standard output. Its keys are part of the format. A reader must ignore a key that it does not know, so that a later version can add one. These keys are always there, and a value that is absent is `null`.

| Key | Value |
| --- | --- |
| `server` | as in [the JSON of a status](#the-json) |
| `current_database` | text: the current database, as the server named it |
| `ledger_database`, `revision`, `lock` | as in the JSON of a status |
| `rows` | array with one object for each row, in ascending order of `seq`. It is empty when the ledger has no row or does not exist |

Each row holds `seq`, `format` and `version` as numbers, and `at`, `kind`, `user`, `build` and `label` as texts. `version` is 0 on a row about the target, and `at` is the server's time in UTC, as `YYYY-MM-DD HH:MM:SS.sss`. The other keys of a row depend on its kind, and a key that its kind does not use is absent. `position`, `elapsed_ms` and `error_code` are numbers, and `ran` and `missing_outcome` are `true` or `false`.

| Kind | Other keys | Keys that `--details` adds |
| --- | --- | --- |
| `started` | `name`, `section`, `position`, `query_id`, `missing_outcome` | `text` |
| `finished` | `name`, `section`, `position`, `elapsed_ms` | |
| `refused`, `unknown` | `name`, `section`, `position`, `elapsed_ms`, `error_code` | `message` |
| `resolved` | `name`, `section`, `position`, `ran` | |
| `applied`, `adopted` | `name`, `checksum` | `down` |
| `reverted` | `name` | |
| `unlocked` | | `message` |
| `disposable`, `protected` | | |

`down` is the array of the statements of the stored down, in their order. It is empty when the migration is irreversible.

### `check`

`check` reads the source, by the rules of [a source that is read from a folder](#a-source-that-is-read-from-a-folder), or takes the built-in one, and sends no request. A sound source gives one line, with the number of its migrations:

```text
the source is sound: 1 migration
```

With any other number the last word is `migrations`, also with 0. A source with an error gives that error.

### `new`

`new "<name>"` writes the next migration file into the source folder. It takes these steps, in this order, and the first one that fails ends it.

1. Make the name of the migration from what was typed: each ASCII letter becomes lowercase, each run of characters that are not ASCII letters or digits becomes one underscore, and underscores at the start and at the end are dropped. So `Add Users` gives `add_users` and `Straße größe` gives `stra_e_gr_e`. When nothing is left, the name is refused with `bad-migration-name`, and nothing is created.
2. Create the source folder if it is missing, with the folders above it.
3. Read the source. A source with an error is refused with that error, and nothing is written.
4. Take the version. With [counter numbering](#numbering) it is one more than the highest version of the source, or 1. With timestamp numbering it is the time in UTC as the number `YYYYMMDDHHMMSS`.
5. When a migration of the source has that version, refuse with `version-taken`.
6. Write the version in the file name. With counter numbering it has at least four digits, and at least as many as the longest version of the source has in its file name, with leading zeros. So after `00001_a.sql` comes `00002_`, and after `1_a.sql` comes `0002_`. With timestamp numbering it is the number as it is.
7. Create the file `<version>_<name>.sql` in the source folder. Nothing that is already there is overwritten. The file holds these lines, each ended with a line feed:

   ```sql
   -- Write the up here: the statements that make the change. End each one with a semicolon.

   -- housemartin:down
   -- Write the down here, below this comment: the statements that undo the up. If the
   -- change cannot be undone, change `down` to `irreversible` in the line above this comment.
   ```

8. Print the path of the file and a line end: the source folder as it was given, then the file name, such as `migrations/0003_add_users.sql`.

The new file is not a sound migration until its up is written, so that a migration with nothing in it is never applied: right after `new`, `check` is refused with `empty-up` for that file. So `new` also needs a sound source, and the migration that the last `new` made must be written before the next `new`.

When the file is written and its path cannot be printed, `new` ends with `output-not-written` and the file stays. So a script must not read status 1 with that kind as "nothing was written".

### `up` and `down`

`up` applies the pending migrations of the source and `down` reverts applied ones, by [the commands of a plan](#the-commands), in [a run](#a-run). With `--dry-run` each takes [a dry run](#a-dry-run) of the same command in place of the run, prints the plan and changes nothing.

| Command and option | What it does |
| --- | --- |
| `up` | applies every pending migration |
| `up --to <version>` | stops at this version, the version included |
| `down <count>` | reverts this many migrations, the highest versions first; a count of 0 is wrong usage, and a count larger than the number of applied migrations is the error of the plan |
| `down --to <version>` | reverts every applied migration above this version; 0 reverts everything |
| `--dry-run` | on both: prints what would be sent, and changes nothing |
| `--yes` | on `down`: goes on with no question |
| `--label <text>` | on both: the [label](adr/0049-where-the-build-and-the-label-come-from.md) of the run, stored as given |

`down` takes exactly one of the count and `--to`. With neither or with both it is wrong usage. Both take [the options that name the server](#the-options-that-name-the-server).

The text is for people and is not part of the format; the options, the exit statuses and the kinds are. It starts with the address, and the database and the cluster when named. A run lists each migration that it applied or reverted, then, for an `up` of a target that is ahead of the source, the versions that have no file, then how many there were or that there was nothing to do. A dry run lists each migration with the text of every statement that would be sent, then says how many there are, or that there is nothing to do, and that nothing was changed. A prepared down prints the same plan. It leaves out the words that nothing was changed when there are migrations to revert. When an `up` or its dry run fails, standard output stays empty and only the error is printed, with its [hint](#the-hint) if it has one. A `down` that fails after it printed its plan leaves the plan there. After a down accepts its plan under the lock, its error on standard error includes the [confirmed reversions and stopping version](#a-run). An `up` that fails gives no list of applied migrations.

Without `--dry-run`, `down` [prepares the down](#a-prepared-down) and prints its plan. If there is nothing to revert, it ends there. Otherwise it asks a question that names the address and what will be done. The question goes to standard error, and the answer is one line of standard input. Only the answer `yes`, in lowercase and with nothing around it, lets it go on, and any other answer ends it with `not-confirmed`. `--yes` goes on with no question. Without `--yes`, when standard input is not a terminal, it is refused with `confirmation-needed` and no question is asked. So the plan can stand on standard output of a `down` that ends with status 1. Without `--yes`, `down` takes a [status](#status) after it printed its plan. When the status says that the target is [marked](#mark) disposable, `down` asks no question and needs no terminal ([record 0083](adr/0083-the-mark-of-a-disposable-target-is-a-row-of-the-ledger.md)). `adopt` asks on every target.

The answer `yes` and the option `--yes` each confirm only the prepared down. No lock is held while the command waits. If either check fails with `down-changed`, the caller must preview and confirm a new plan.

The exit status is 0 when the command did what was asked, also when there was nothing to do and for a dry run, 1 when it was refused or failed, also for an answer that is not `yes`, and 2 when it was typed wrong. Both commands print their result after the run, so with `output-not-written` the run may have been carried out: a script must not read status 1 with that kind as "nothing was changed", and reads a `status` to find out. When the plan of a `down` cannot be printed, this comes before the question and nothing is changed.

### `adopt`

`adopt` records migrations as applied without running them, by [the plan of an adopt](#the-plan-of-an-adopt), in [a run](#a-run) ([record 0082](adr/0082-adopt-records-and-runs-nothing.md)).

| Option | What it does |
| --- | --- |
| `--to <version>` | records up to this version, the version included. It is required |
| `--dry-run` | prints what would be recorded, and changes nothing |
| `--yes` | goes on with no question |
| `--label <text>` | the [label](adr/0049-where-the-build-and-the-label-come-from.md) of the run, stored as given |

It also takes [the options that name the server](#the-options-that-name-the-server). The text is for people and is not part of the format; the options, the exit statuses and the kinds are. `adopt` first takes [a dry run](#a-dry-run). It prints the address, the database and the cluster when named, each migration that would be recorded and how many there are, and says that an adopt runs none of them and that nothing checks that the target already holds their result. With `--dry-run`, or when there is nothing to record, it says that nothing was changed and ends there, without that sentence. Otherwise it asks as [`down`](#up-and-down) does, also with the same error kinds, but on every target, a disposable one too, and `--yes` goes on with no question. After the run it lists each migration that it recorded, and how many. The exit statuses are those of `down`, and with `output-not-written` the migrations may have been recorded.

There is no prepared adopt. The run makes its plan again under the lock, so when another run changes the ledger while the command waits for the answer, the adopt can record other migrations than it listed. The text after the run says which ones it recorded.

### `rebuild`

`rebuild` reverts every applied migration and applies every migration again, by [the plans of a rebuild](#the-plans-of-a-rebuild), in [a run](#a-run). It asks no question and has no `--yes`, because the [mark](#mark) is the consent ([record 0014](adr/0014-protected-unless-marked-disposable.md)). It has no `--dry-run` and no `--to`. It takes `--label <text>`, the [label](adr/0049-where-the-build-and-the-label-come-from.md) of the run, and [the options that name the server](#the-options-that-name-the-server).

The text is for people and is not part of the format; the options, the exit statuses and the kinds are. It prints the address, the database and the cluster when named, each migration that it reverted and how many or that there was nothing to revert, then each migration that it applied and how many or that there was nothing to apply. When it fails, standard output stays empty and only the error is printed, with its [hint](#the-hint) if it has one. The exit statuses are those of [`up`](#up-and-down), and with `output-not-written` the rebuild was carried out.

### `resolve`

`resolve` records [a resolve](#resolve) of one statement. It takes [the steps of a resolve](#the-steps-of-a-resolve) with the settings of the source, writes [one row](#the-row) `resolved` and sends no statement of a migration ([record 0063](adr/0063-how-resolve-is-typed.md)). It cannot check what a person says, so the person checks the target first.

| Option | Holds |
| --- | --- |
| `--migration <version>` | The version of the statement's migration: a whole number from 1 to 18446744073709551615 |
| `--section <up\|down>` | The section of the statement: `up` or `down`, in lowercase |
| `--statement <position>` | The position of the statement in its section: a whole number from 1 to 4294967295 |
| `--at <UUID:LAST>` | The [ledger revision](#the-ledger-revision) from the status reviewed for this decision, or from the hint under `statement-failed` |
| `--ran` | The resolution: the statement ran |
| `--not-run` | The resolution: the statement did not run |
| `--label <text>` | [The label](adr/0049-where-the-build-and-the-label-come-from.md) of the run, stored as given. Without the option the label is empty |

The first three options hold the three values that the error which named the statement gives. All three and `--at` are required, along with exactly one of `--ran` and `--not-run`: there is no default resolution. A missing option, both flags, neither flag and a value that the table does not allow are wrong usage, and no request is sent. The command also takes [the options that name the server](#the-options-that-name-the-server).

The text that `resolve` prints is for people and is not part of the format. It holds, in this order: the address; the database and the cluster, when named; the statement and the resolution that were recorded; and what the next `up` or `down` does with the statement. The exit status is 0 when the row was written, the lock was released and the text was printed.

`resolve` ends with a kind of a source or of a folder that is read, with a kind that [a run of `resolve`](#the-error-kinds-of-a-run) can end with, with the kind of [a ledger](#the-checks-of-a-ledger) that the checks refuse, with `statement-not-resolvable`, or with one of [the kinds of the command line](#the-error-kinds-of-the-command-line). With `lock-not-released` and with `output-not-written` the row is written, so a script must not read status 1 with one of those two kinds as "nothing was recorded". With `request-failed` the row may be written too, when the answer to its write was lost, and with `lock-lost`, when the lock was lost after the write.

### `unlock`

`unlock` clears the lock that a dead run left, by [an unlock](#unlock) ([record 0064](adr/0064-unlock-on-the-command-line.md)). It cannot check that no run is alive, so a person makes sure of it first. It takes these steps, in this order, and the first one that fails ends it.

1. Take [a status](#status) of the target with the source. It changes nothing.
2. Print the address, and the database and the cluster when named.
3. If there is no lock, end with `not-locked`.
4. Print the holder's four values and the warning about a live run.
5. With `--since`, compare the time as text with `since` or `since` followed by one space and `UTC`. Nothing is trimmed. A mismatch gives `since-differs`.
6. Without `--since`, ask, as [`down`](#up-and-down) asks: the question names the address and the lock, it goes to standard error, and the answer is one line of standard input. Only the answer `yes`, in lowercase and with nothing around it, goes on, and any other answer ends the command with `not-confirmed`. When standard input is not a terminal, the command is refused with `confirmation-needed` and no question is asked.
7. Take [the steps of an unlock](#the-steps-of-an-unlock) with the four values that step 1 read and with the settings of the source.
8. Print one line that says that the lock was cleared and that the ledger holds a row for it.

Nothing is changed before step 7.

| Option | Holds |
| --- | --- |
| `--since "<time>"` | Names the lock by its time, as it is shown. No question is asked |
| `--label <text>` | [The label](adr/0049-where-the-build-and-the-label-come-from.md) of the run, stored as given. Without the option the label is empty |

There is no `--yes`. A person must verify that the run and all its requests have stopped, then confirm the inspected lock or give its time to a script. Never have a script read the time and pass it on automatically. The command also takes [the options that name the server](#the-options-that-name-the-server).

The text that `unlock` prints is for people and is not part of the format; the options, the exit statuses and the kinds are. The exit status is 0 when the lock was cleared, the row was written, the lock of the unlock was released and the text was printed. The lines of steps 2 and 4 can stand on standard output of an `unlock` that ends with status 1.

`unlock` ends with a kind of a source or of a folder that is read, with a kind that [a status](#the-kinds-that-a-status-can-end-with) can end with, with a kind that [a run of `unlock`](#the-error-kinds-of-a-run) can end with, or with one of [the kinds of the command line](#the-error-kinds-of-the-command-line). A ledger that the checks refuse ends it at step 1, and the lock stays. A mismatch calls for fresh inspection. It gives no command to clear the new holder. With `unlock-not-recorded`, with `lock-not-released`, with `lock-lost` and with `output-not-written` at step 8 the lock that was named is cleared, so a script must not read status 1 with one of those kinds as "nothing was changed". With `request-failed` at step 7 it may be cleared too ([failure during takeover](#when-a-step-of-an-unlock-fails)).

### `mark`

`mark disposable` and `mark protected` set [the mark](#mark) of the target. Exactly one of the two words is required.

| Option | Holds |
| --- | --- |
| `--yes` | On `mark disposable`: goes on with no question |
| `--label <text>` | [The label](adr/0049-where-the-build-and-the-label-come-from.md) of the run, stored as given. Without the option the label is empty |

The command also takes [the options that name the server](#the-options-that-name-the-server). It prints the address, and the database and the cluster when named. `mark disposable` then asks as [`down`](#up-and-down) does, with the same error kinds, but on every target, because it takes that question away. `mark protected` asks nothing, because it only makes a target safer. The last line says what the target is now and what `down` and `rebuild` do there. When the target already has the mark, it says so and that no row was written, and `mark disposable` has asked before that.

The text is for people and is not part of the format; the words, the options, the exit statuses and the kinds are. The exit status is 0 when the target has the mark and the text was printed, 1 when the command was refused or failed, and 2 when it was typed wrong. `mark` ends with a kind of a source or of a folder that is read, with a kind that [a run of `mark`](#the-error-kinds-of-a-run) can end with, or with one of [the kinds of the command line](#the-error-kinds-of-the-command-line). With `lock-not-released` the target has the mark. With `output-not-written`, with `request-failed` and with `lock-lost` it may have it, so a script must not read status 1 with one of these kinds as "nothing was changed", and reads a `status` to find out.

### Output and exit status

| Status | When |
| --- | --- |
| 0 | The command did what was asked |
| 1 | It was refused, or it failed |
| 2 | It was typed wrong |

A result goes to standard output. An error goes to standard error as `error (<kind>): <message>` and a line end, where the kind is the error's stable name. A message can end with the lines of another tool, as `settings-not-toml` does with those of the TOML reader. Wrong usage has the parser's own message on standard error, whose text is not part of the format. The texts for people are not part of the format. The kinds and the statuses are.

### The hint

After the line of some errors, a command writes a *hint* to standard error: a line that starts with `hint:` and says what to check first, and then each command to type, alone on its line after two spaces ([record 0065](adr/0065-the-command-line-writes-the-hint.md)).

| Error | The hint gives |
| --- | --- |
| `statement-failed`, when the server answered with an error code other than 0 and the error holds a revision | both `resolve` commands, each with that revision as `--at`, after a check of the target if the statement could have changed something or left work running |
| any other `statement-failed`, `outcome-not-written`, `statement-waiting-for-a-person`, `ledger-changed` | `status` for a fresh review of the attempt and target |
| `request-failed` after `down` accepted its plan under the lock | `status` and a fresh `down --to N --dry-run` using the original stopping version, to review only after inspecting the target |
| `locked`, `lock-not-released` | `unlock --since "<time>"` after checking that the holder and its queries have stopped |
| `folder-not-read` | `new`, to make the folder and its first migration |
| `lock-lost` that holds a statement | `status` for a fresh review of the attempt and target |

Where a hint or the text of `status` gives both `resolve` commands, the one with `--not-run` comes first.

No other error has one. `lock-lost` with no statement has none, because it leaves no statement of this run to resolve, and a lock that is there is not one that this run may clear. `unlock-not-recorded` has none because its lock is already cleared. `statement-not-parsed` never has a hint. A failure of a parse request or a preview never creates a statement to resolve. A preview can still see a statement waiting from a different run. Before resolving a statement that `status` shows, make sure the run and query have stopped, and verify the outcome on the target.

A command in a hint starts with the file name of the program that was started. It repeats `--source`, `--url`, `--user`, `--database`, `--cluster` and `--ask-password` as they were typed, and the command `new` repeats `--source` alone. A `--source` that names the default folder is not repeated. A value that a POSIX shell would split or change is in single quotes. An address is repeated only after the command accepted it, by the rules of [the options that name the server](#the-options-that-name-the-server). A hint never holds the password that was typed at the terminal, or anything that came from a variable.

The text of `status` gives an unlock hint under a lock that is held. For a statement waiting for a person, only a verified revision with no observed holder permits both `resolve` commands. Each carries the reviewed revision as `--at`. Wait for the lock to clear, check that the run and query have stopped and inspect the target first. A failed parse check alone calls for no resolution.

A hint is for people and its text is not part of the format. A program reads the kind of the error and never the hint.

### The error kinds of the command line

A command ends with a kind of a source, of a folder that is read, of [a status](#the-kinds-that-a-status-can-end-with) or [a history](#history), of [a run](#the-error-kinds-of-a-run) (`up`, `down`, `adopt` and `rebuild`), of [a dry run](#the-kinds-that-a-dry-run-can-end-with) (`up`, `down` and `adopt`), with one of the kinds that the part on `resolve`, the part on `unlock` or the part on `mark` names, or with one of these.

| Kind | When | The error holds |
| --- | --- | --- |
| `bad-migration-name` | The name that was given to `new` holds no ASCII letter or digit | the name as given |
| `version-taken` | A migration of the source has the version that `new` took | the version, and that migration's file name |
| `folder-not-created` | The source folder cannot be created | its path, and what the operating system answered |
| `file-not-written` | The new file cannot be created or written | its path, and what the operating system answered |
| `output-not-written` | A result cannot be written to standard output | what the operating system answered |
| `variable-not-utf8` | A variable that the command reads holds text that is not UTF-8 | the name of the variable |
| `credentials-in-address` | The address holds a user name or a password | nothing, so that no password is repeated |
| `parameter-in-address` | The query of the address holds a parameter other than `database` | the name of each such parameter, as it was typed and in the order typed, and never a value |
| `unsupported-scheme` | The address starts with neither `http://` nor `https://` | the address |
| `no-root-certificates` | An `https://` address, and no root certificate of the system can be used | nothing |
| `not-a-terminal` | `--ask-password` when standard input is not a terminal | nothing |
| `password-not-read` | The password cannot be read from the terminal | what the operating system answered |
| `runtime-not-started` | The runtime that the command needs cannot be started | what the operating system answered |
| `confirmation-needed` | A command must ask and standard input is not a terminal: `down` on a target that is not disposable, or `adopt`, because it has something to revert or to record and neither `--yes` nor `--dry-run` was given, `mark disposable` without `--yes`, or `unlock`, because it found a lock and `--since` was not given | the option of the command that goes on with no question |
| `not-confirmed` | The answer to the question of `down`, of `adopt`, of `mark disposable` or of `unlock` is not `yes`, or cannot be read | the answer, or what the operating system answered, and the option of the command that goes on with no question |
| `since-differs` | `unlock --since` names another time than the lock that was read holds | the time that was named, and the `since` of the lock |

These kinds have no case in the conformance suite. Each implementation tests them on real folders, and against a real server where a request is sent.

## Order of checks of a source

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
| `bad-ledger-database` | `ledger_database`, or the name that a caller gave to the runner in place of it, is not a valid name | `value` |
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
| `insert-format-data` | In a statement with the word `INSERT`, a later `FORMAT` is followed neither by `(` nor by a name and then the end of the statement | `file`, `line` |
| `statement-after-values` | A statement follows an INSERT that holds data after `VALUES`, in the same section | `file`, `line` (the first token of the statement that follows) |
| `semicolon-in-values` | In the data after `VALUES`, a `;` other than the one that ends the statement: in a string, a quoted name, a comment or a heredoc, or a semicolon token at depth 1 or more | `file`, `line` |
| `session-statement` | A statement starts with `USE`, with `SET` other than `SET DEFAULT ROLE`, or with `CREATE TEMPORARY` or `CREATE OR REPLACE TEMPORARY` | `file`, `line` (the first token of the statement) |
| `missing-marker` | The text has no marker | `file`, `line` (the last line of the text) |
| `bad-marker` | A comment holds `housemartin:` and is not a marker alone on its line | `file`, `line` |
| `duplicate-marker` | A marker follows another marker | `file`, `line` (the second marker) |
| `marker-in-statement` | A marker stands while a statement is open | `file`, `line` |
| `empty-up` | The first marker has no statement before it | `file`, `line` |
| `empty-down` | `-- housemartin:down` has no statement after it | `file`, `line` |
| `statement-after-irreversible` | A statement follows `-- housemartin:irreversible` | `file`, `line` (the first token of the statement) |
| `second-statement` | With `one_statement_per_migration = true`, the up or the down holds a second statement | `file`, `line` (the first token of the second statement) |
| `duplicate-version` | Two or more migrations have the same version | `version`, `files` |
| `version-gap` | With counter numbering, a version is missing | `missing` |
| `sequence-number-gap` | A sequence number of the ledger is missing, or the first row is not 1 | `missing` |
| `duplicate-sequence-number` | Two or more rows of the ledger have the same sequence number | `seq` |
| `unknown-row-format` | A row of the ledger was written under a format version other than 1 | `seq`, `value` |
| `unknown-row-kind` | A row of the ledger has a kind that is not one of the eleven | `seq`, `value` |
| `bad-row` | A row of the ledger does not fit its kind | `seq` |
| `statement-waiting-for-a-person` | A statement in the ledger is waiting for a person | `version`, `section`, `position` |
| `migration-partly-reverted` | An `up` or an `adopt` finds a migration that a `down` left partway | `version` |
| `migration-partly-applied` | A `down`, an `adopt` or a `rebuild` finds a migration that an `up` left partway | `version` |
| `version-not-in-source` | `up --to` or `adopt --to` names a version that the source does not hold | `version` |
| `version-not-applied` | `down --to` names a version, other than 0, that is not applied | `version` |
| `down-count-too-large` | `down N` asks for more migrations than are applied | `count`, `applied` |
| `applied-migration-changed` | The file of an applied migration has another checksum | `version`, `file` |
| `applied-migration-missing` | An applied migration has no file and is below the highest version in the source | `version`, `name` |
| `pending-below-applied` | A pending migration of the source is below the highest applied or partly applied version | `version`, `file`, `highest_applied` |
| `done-statement-changed` | A statement that is done was changed or removed | `version`, `position` |
| `irreversible-migration` | A `down` would revert an irreversible migration | `version` |
| `target-protected` | A `rebuild` finds a target that is not marked disposable | none |
| `statement-not-resolvable` | A `resolve` names a statement that the ledger does not hold to resolve | `version`, `section`, `position` |

In the cases, a number is a JSON number, `file` and `files` hold file names as given, and `files` is in ascending byte order. `line` is a JSON number, counted as [What a statement is](#what-a-statement-is) says, and `character` is text such as `U+1680`. For a ledger, `seq` and `missing` are JSON numbers, and `value` is a number for `unknown-row-format` and text for `unknown-row-kind`. For a plan, `version`, `position`, `count`, `applied` and `highest_applied` are JSON numbers, `section` is `up` or `down`, and `name` and `file` are text. For a resolve, `version` and `position` are JSON numbers and `section` is `up` or `down`.
