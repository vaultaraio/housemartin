# The captures

What a real ClickHouse server did with the SQL texts behind the rules in [The statements of a migration](format.md#the-statements-of-a-migration). Each heading below has the name of a heading there. The rules are in [format.md](format.md) alone. This document is their evidence, and an implementation does not need it.

## How to read this document

A *probe* is one SQL text that was sent to the server. [probes.json](../conformance/captures/probes.json) holds the SQL of each one, and [answers.json](../conformance/captures/answers.json) holds what the server answered. [The conformance README](../conformance/README.md#the-captures) describes both files and how to capture again. A test checks the splitter against every probe, without a server.

- Every fact here comes from ClickHouse 27.1.1.785, captured on 22 December 2026.
- In the name of a probe, `*` stands for any text, and `{a,b}` for `a` or `b`. So `heredoc-{tag,digit-tag}*` is every probe whose name starts with `heredoc-tag` or `heredoc-digit-tag`.
- "200" is the HTTP status of success. "Code 62" is the error code of the server, which is a syntax error. The other codes are named where they come up.
- "Stored" names the rows that the tables held afterward. "Ignored" means that the server answered 200 and gave no sign that it left out a part of the text.

### The captured server

- Its own profile has asynchronous inserts on (`async_insert` is 1), and it waits for each insert. An INSERT whose data it refuses is therefore refused through `WaitForAsyncInsert`. The answers depend on this profile as well as on the version.
- Each probe was sent with the settings of that profile, apart from the request settings that the probe names.
- The probes use six small tables, each with one column. `t`, `format` and `values` have a `String` column `s`, `f` has a `String` column named `format`, `d` has a `Dynamic` column `v`, and `dt` has a `Date` column `v`.
- The HTTP interface runs one statement in each request. It refuses a second one with code 62, "Multi-statements are not allowed", and names the place of the first top-level semicolon (`two-statements`). So a probe that ends with a second statement shows where the server cuts. Its code 62 means nothing else, and the tables leave it out where the cut is what the probe shows.
- The server also gave its own tokens for each probe, through its function `tokenizeQuery`. For every probe that the splitter accepts, those tokens give the same statements as the splitter, except for the literals with wrong digits under [Tokens](#tokens).

## What a statement is

Rules: [What a statement is](format.md#what-a-statement-is).

| The text | What the server did | Probes |
| --- | --- | --- |
| Nothing but white space, comments and semicolons | Code 62, "Empty query" | `empty-*` |
| One statement, alone or with semicolons or a comment after it | 200 | `one-statement`, `one-statement-*` |
| Comments before, inside and after a statement | Cut at the semicolon after them | `statement-keeps-comments` |
| A semicolon inside parentheses, square brackets or braces | Its lexer reads a semicolon there. Code 62 | `semicolon-in-{parentheses,square-brackets,braces}` |
| Each white space character of the list, after `SELECT 1;`. The space has no probe of its own here: it stands between the tokens of most probes | 200 | `white-space-{0,1,2,3,f}*` |
| A tab, U+00A0 and U+3000 between tokens | White space | `white-space-between-tokens` |
| U+1680 after `SELECT 1;` | Not white space: an error token | `white-space-not-ogham-space` |

**The sweep.** One more request asked the server how it reads every control character and every code point above ASCII, each directly after a number. The white space was exactly the list in the format, and CR, which the text of a migration never holds. `‘` and `“` opened a string and a quoted name, and U+2212 was a minus sign. Every other one was an error token.

## Tokens

Rules: [Tokens](format.md#tokens). The first column is the number of the token rule.

| Rule | The text | What the server did | Probes |
| --- | --- | --- | --- |
| 2 | A `;` after `--`, `//`, `# ` or `#!`, with or without a space after `--` and `//` | In the comment, which ends at the LF | `dash-comment-{semicolon,no-space,empty}*`, `slash-comment-{space,no-space}*`, `hash-comment-*` |
| 2 | U+2028 in a line comment | Does not end it | `dash-comment-line-separator` |
| 2 | `//*` | A line comment | `slash-comment-star-wins` |
| 2 | One `/` | Division | `slash-single-is-division` |
| 3 | A `;` in a block comment, also in one that nests | In the comment | `block-comment-{semicolon,nested}*` |
| 3 | `/*/ ;c */`, `/**/` and `/***/` | One comment each | `block-comment-{slash-after-opening,empty,stars}*` |
| 3 | `*/` with no comment open | The two characters `*` and `/` | `block-comment-closing-alone` |
| 4 | A `;`, a doubled quote, an escaped quote and an escaped backslash in a `'` string | As the rule says | `string-{semicolon,doubled-quote,backslash-quote,escaped-backslash}*` |
| 4 | A typographic string that holds a `;` or ends in a backslash | One string. The backslash escapes nothing | `typographic-string-{semicolon,no-escape}*` |
| 5 | The same in a name in backticks or double quotes | As the rule says | `backtick-name-{semicolon,doubled-quote,backslash-quote}*`, `double-quote-name-{semicolon,doubled-quote,backslash-quote}*` |
| 5 | The same in a name with typographic quotes | One name. The backslash escapes nothing | `typographic-name-{semicolon,no-escape}*` |
| 5 | `“”` | An empty quoted name. Code 62 | `typographic-name-empty` |
| 6 | Tags of letters, digits and underscores, and the empty tag | A heredoc that holds its `;` | `heredoc-{tag,empty-tag,digit-tag,digit-letter-tag,underscore-tag,mixed-tag}*` |
| 6 | `$a-b$`, `$a b$`, `$a;b$`, `$é$` and a backtick between two `$` | No heredoc | `heredoc-not-opened-*` |
| 6 | `$A$x;y$a$z$A$` | One heredoc: the letter case of the tag counts | `heredoc-letter-case*` |
| 6 | `$tag$a$tag$b$tag$` | The heredoc ends at the first closing tag, and `b$tag$` is a word | `heredoc-first-closing-tag` |
| 6 | `$$$x$$$` | The heredoc `$$$x$$`, then a lone `$` | `heredoc-three-dollars` |
| 6 | A heredoc directly after a heredoc, a string or a `)` | A heredoc for its lexer. Code 62 from its parser | `heredoc-{back-to-back,after-string,after-parenthesis}` |
| 7 | `a$b$`, `_$x$`, `x$y$`, `$x` and `$1` | One word each | `dollar-in-word*`, `dollar-word-*` |
| 7 | A lone `$` | A token of its own. Code 62 | `dollar-lone` |
| 7 | A keyword as a name, `SELECT select` | A name | `keywords-are-names` |
| 8 | `1.5`, `0x1F`, `1e3`, `.5` and `1_000` | One number each | `number-forms` |
| 8 | A space between a number and `--` | A number, then a comment | `number-dash-space` |
| 8 | `max_threads = 1.0.FORMAT CSV` in an INSERT, then text. For the splitter, `1.0.FORMAT` is one number | The number `1.0`, a `.` of its own and the word `FORMAT`. Its parser stops at the `.`, so it reads no `FORMAT` clause either. Code 62 | `insert-settings-number-dot-then-format` |
| 10 | Every other printable ASCII character, alone and in pairs such as `!=` and `->` | `&`, a lone `!` and a `\` that is not before `G` are error tokens. None of them holds a `;`, so reading them one at a time gives the same statements | `other-characters`, `other-characters-pairs` |
| 10 | U+2212 | A minus sign. Two of them start no comment | `unicode-minus`, `unicode-minus-twice` |
| 10 | `\G$$;$$` | The token `\G`, then a heredoc | `vertical-delimiter-then-heredoc` |

**Hex and binary literals.** For the splitter, `x'41'` is the word `x` and then a string. For the server it is one token. Both cut at the same places, because the server accepts only digits in it (`hex-literal-{then-select,upper-case-then-select}`, `binary-literal-{then-select,upper-case-then-select}`). With other content, such as `x'4;1'`, the server reads an error token that runs to the end of the text, so no statement that holds one can run: code 62 (`hex-literal-{bad-digit,escaped-quote}*`, `binary-literal-bad-digit`). The letters `e` and `r` before a string start no such literal (`prefix-letters-other-than-x-and-b`).

**A `.` before a digit.** The server ends a number that starts with a `.` before a letter. It reads `SELECT 1, .5abc` as the number 0.5 with the alias `abc` (`number-leading-dot-then-word`). After some tokens, the `.` starts no number. It is then a token of its own, and the digits and letters after it are one word:

| Before the `.` | Probes |
| --- | --- |
| A name, as in `db.2024_events` | `number-after-name-and-dot` |
| A keyword, a `)`, a `]`, a quoted name and a number | `number-dot-after-word-bracket-name-and-number` |
| The keyword `BY`. So `PARTITION BY .5FORMAT CSV` holds no `FORMAT`. Code 62 | `insert-function-partition-by-leading-dot-then-format` |

## Lexical errors

Rules: [Lexical errors](format.md#lexical-errors).

| Error kind | The text | What the server did | Probes |
| --- | --- | --- | --- |
| `unclosed-string` | A string or a literal with no end | Code 62 | `string-unclosed*`, `typographic-string-unclosed-*`, `hex-literal-unclosed`, `binary-literal-unclosed` |
| `unclosed-quoted-name` | A quoted name with no end | Code 62 | `backtick-name-unclosed*`, `double-quote-name-unclosed*`, `typographic-name-unclosed-*` |
| `unclosed-block-comment` | A block comment with no end | Code 62 | `block-comment-unclosed*`, `values-block-comment-unclosed` |
| `unclosed-heredoc` | `$tag$abc` and `$a$a$` | Read as a word: code 47, an unknown name | `heredoc-unclosed-{tag,line-two,shared-dollar}` |
| `unclosed-heredoc` | `$tag$a;b` and `$a$a$; SELECT 2` | Cut at the `;` | `heredoc-unclosed-{tag-with-semicolon,shared-dollar-then-select}` |
| `unclosed-heredoc` | `$$abc` | A lone `$`, then a word. Code 62 | `heredoc-unclosed-empty-tag` |
| `ambiguous-number-end` | `1e--2` | The number `1e-`, so no comment. Code 62 | `number-exponent-dashes` |
| `ambiguous-number-end` | `0x1--2` | A number, then a comment. 200, with the answer `1` | `number-hex-dash-comment` |
| `ambiguous-number-end` | `1-- x`, `1.-- x`, `1_-- x` and `1a-- x`, then a `;` on the next line | A comment, then cut at the `;`. `1_` and `1a` are words for its lexer | `number-{dash-comment-line-feed,dot-dash-comment,underscore-dash-comment,letter-dash-comment}` |
| `ambiguous-number-end` | `1$x$;$x$` | A number, then a heredoc. Code 62 | `number-then-heredoc` |
| `ambiguous-number-end` | `1e-a$$;$$` | `1e-a` is one wrong number, then a heredoc. Code 62 | `number-exponent-sign-then-word-and-heredoc` |
| `ambiguous-number-end` | `0x1e-a`, where `a` is 1 | `0x1e` minus `a`. 200, with the answer 29 | `number-hex-minus-name` |
| `ambiguous-number-end` | `.5FORMAT CSV` and `.5VALUES` in an INSERT | A number, then the keyword. Stored the data after it. A splitter that missed the keyword would cut inside the data | `insert-settings-leading-dot-then-{format,values}` |
| `unexpected-character` | A `#` before anything but a space or `!` | Code 62 | `hash-{no-space,tab,line-feed,at-end,line-two}` |
| `unexpected-character` | Control characters, letters and symbols that are not ASCII | Code 62 | `character-*`, `white-space-not-ogham-space`, `heredoc-not-opened-non-ascii-tag` |
| `unexpected-character` | A lone `’` or `”` | Code 62 | `typographic-{string,name}-lone-closing-quote`, `typographic-string-closing-quote-twice` |

Some of these probes have a `;` before the error, and the server refuses them for the second statement before it comes to the error. Their evidence is not the code 62 but the error token that the server's lexer gives at that place: `{string,backtick-name,double-quote-name,typographic-string,typographic-name,block-comment}-unclosed-line-two`, `hash-line-two`, `character-{nul,delete,control}` and `white-space-not-ogham-space`.

The four kinds `unclosed-string`, `unclosed-quoted-name`, `unclosed-block-comment` and `unexpected-character` are errors for the server's lexer too, so they refuse no valid SQL outside the data of an INSERT. There is one more reason to refuse the characters of `unexpected-character`. A later server may read one of them as an opening quote or as a comment, and it could then hide a semicolon.

**Inside a value.** A `Dynamic` column reads a value in brackets as raw text, so it accepts an opening with no end there. The splitter reads the data with its own lexer, and refuses it.

| The text | What the server did | Probes |
| --- | --- | --- |
| A backtick, `"`, `‘`, `“`, `/*` or `$$` with no end inside the brackets | Stored the text as it is. In the probes for `‘` and `“` it also ignored a `; SELECT 2; ')` after the value | `dynamic-unclosed-{backtick,double-quote,typographic-string,typographic-name,block-comment,heredoc}-inside-brackets` |
| A `'` with no end inside the brackets | Code 62 | `dynamic-unclosed-string-inside-brackets` |

## Data after FORMAT

Rules: [Data after FORMAT](format.md#data-after-format).

### Data after a format name

The splitter refuses every row, although the server accepted these texts.

| The text | What the server did | Probes |
| --- | --- | --- |
| `FORMAT CSV`, then rows that hold a `;` | Stored with the `;` | `insert-format-csv-data` |
| `FORMAT Values ('v1'), ('v2')` | Stored both rows | `insert-format-values-data` |
| Keywords in lowercase, a format name in backticks, double quotes or typographic quotes, or a comment between `FORMAT` and the name | Stored the data | `insert-format-lowercase`, `insert-format-{double-quoted,backtick,typographic}-name`, `insert-format-comment-before-name` |
| A comment after the name, on the same line or the next | Stored the comment as a row | `insert-format-csv-{dash-comment,comment-next-line,block-comment}` |
| `SETTINGS` after the name | Stored the clause as a row | `insert-format-csv-settings-after-name` |
| Before the `FORMAT`: `WITH`, `RETURNING`, a column list, a table function or `SETTINGS` | Stored the data. The table function, `null`, keeps no row | `insert-with-prefix`, `insert-returning-then-format`, `insert-column-list-then-format`, `insert-function-call-then-format`, `insert-settings-{before-format,true-value,two,name-select,name-without-value-then-format}`, `insert-settings-parameter-value-{select,dotted-name}` |
| `EXPLAIN AST` before the INSERT | 200. It did not read the data as SQL | `insert-explain` |

### No data after the format name

The splitter accepts every row. The last two do no harm, because neither the `;` nor the white space before it is part of the text of the statement. A runner that sends the text never sends them.

| The text | What the server did | Probes |
| --- | --- | --- |
| Nothing after the name, or an LF | 200. Stored nothing | `insert-format-csv-{nothing,line-feed}`, `insert-format-comment-before-name-nothing` |
| A `;` directly after the name | Code 62, "excessive ';' symbol before data" | `insert-format-csv-semicolon` |
| White space and then a `;` after the name | Stored the `;` as a row | `insert-format-csv-{space-semicolon,line-feed-semicolon}` |

### A FORMAT that no name follows

The splitter refuses the first row. It does not check a `FORMAT` before `(`, and the server read no data after one.

| The text | What the server did | Probes |
| --- | --- | --- |
| A format name as a string, or nothing after `FORMAT` | Code 62 | `insert-format-{string-name,no-name-at-end}` |
| `(` after `FORMAT`, with or without a space, also after a SELECT from `input` | Code 62, "Expected identifier" | `insert-format-no-name`, `insert-format-parenthesized-name`, `insert-format-parenthesized-name-no-space`, `insert-input-call-format-parenthesized-name` |

### The word format as a name

The splitter accepts the first three rows and refuses the others, although the server reads a name in them.

| The text | What the server did | Probes |
| --- | --- | --- |
| The function `format(...)` in an INSERT ... SELECT | Stored the text that it made | `insert-select-format-function` |
| A table named `format` before a column list | A table. Stored `x` | `insert-table-named-format-column-list` |
| `format` before the word `INSERT` | A name. Stored `x` | `format-word-before-insert` |
| A table named `format` before `FORMAT`, `VALUES` or `SELECT`, also after `TABLE` | A table. Stored the data | `insert-table-named-format-{data,values}`, `insert-table-keyword-then-format-table*` |
| `INSERT INTO format.t` | The database `format`, which does not exist: code 81 | `insert-database-table-format` |
| A column named `format` in a column list | Stored `x` | `insert-column-named-format-values` |
| A column or an alias named `format` in a SELECT | A name | `insert-select-column-named-format`, `insert-select-alias-named-format*`, `insert-function-select-body` |
| `PARTITION BY format FORMAT CSV` in a table function | Read `format` as a column. Code 48, not supported by that function | `insert-function-partition-by-format-column` |

### FORMAT after a SELECT, and calls to input

In a statement with `INSERT`, the splitter refuses each text with something other than white space or a `;` after a format name, a comment too, which the server reads as a comment. It accepts the others.

| The text | What the server did | Probes |
| --- | --- | --- |
| A SELECT that starts with `WITH` | Stored the row | `insert-select-with` |
| `FORMAT` after a SELECT, alone or with a comment | Stored the row of the SELECT | `insert-select-format-{json,comment}` |
| `FORMAT CSV` after a SELECT, then more text | Read the text as SQL. Code 62 | `insert-select-format-{then-select,extra-line}`, `insert-select-comma-then-format` |
| `input(...)` and data after `FORMAT`, also in each kind of quotes, with a space or a comment before the `(`, in a subquery, or as `` `\x69nput` `` | Stored the data | `insert-input-call`, `insert-input-call-{backtick,double-quote,typographic,space,comment,subquery,escaped-name}` |
| `INPUT(...)`, `system.input(...)` or `` `in\put`(...) ``, then data | Not the function `input`. Code 62 | `insert-input-call-{upper-case,database-prefix,other-escape}` |
| `input` with nothing after the format name | 200. Stored nothing | `insert-input-call-format-nothing` |
| `input` with no `FORMAT` clause, then text | Code 477, "FORMAT must be specified for function input()" | `insert-input-call-without-format` |
| The same with `SETTINGS input_format = 'CSV'`, which gives the format | Read the text as SQL. Code 62 | `insert-input-call-format-from-setting` |
| `FORMAT CSV` after a SELECT with no INSERT, then text | Read the text as SQL. Code 62 | `format-word-without-insert` |
| `COPY t FROM STDIN`, then text. `COPY` is a keyword of this server, and the statement has no word `INSERT` | Read the text as SQL. Code 62 at the `;`. So a COPY statement takes no data from the text after it: only an INSERT does | `copy-from-stdin` |

### An INSERT in parentheses

The splitter refuses every row except the one with the `FORMAT` of the `EXPLAIN` after the `)`, also where the server answered 200.

| The text | What the server did | Probes |
| --- | --- | --- |
| After `EXPLAIN AST`, with data after the `)` | 200. Everything after the format name is data for it, the `)` and any `;` included | `explain-ast-parenthesized-insert-{format-data,format-data-same-line,settings-format-data,input}` |
| After `EXPLAIN AST`, with nothing after the `)` | 200 | `explain-ast-parenthesized-insert-format-nothing` |
| After `EXPLAIN AST`, with data before the `)` | Code 62 | `explain-ast-parenthesized-insert-data-before-bracket` |
| After `EXPLAIN AST`, in two pairs of parentheses | Code 62 | `explain-ast-two-parentheses-insert-format-data` |
| After `EXPLAIN SYNTAX`, after `CREATE HANDLER ... AS`, or alone | Code 62 | `explain-syntax-parenthesized-insert-format-data`, `create-handler-parenthesized-insert-format-data`, `insert-parenthesized` |
| With a SELECT, and the `FORMAT` of the `EXPLAIN` after the `)` | 200 | `explain-ast-parenthesized-insert-select-then-format` |
| With a SELECT and a `FORMAT` inside the parentheses | Code 62: it read what follows as SQL | `explain-ast-parenthesized-insert-select-format-inside` |

### Texts that a server refuses anyway

The splitter refuses each of these texts that has more than a format name after a `FORMAT`, and accepts the rest.

| The text | What the server did | Probes |
| --- | --- | --- |
| `INSERT` without `INTO` | Code 62 | `insert-without-into`, `insert-without-into-input` |
| A second INSERT after `PARALLEL WITH`, with `FORMAT` and then data | Code 62: it read the data as SQL | `insert-parallel-with-insert` |
| `INSERT INTO table FORMAT CSV` and `INSERT INTO function FORMAT CSV`, where both words are always keywords | Code 62 | `insert-table-keyword-is-always-keyword`, `insert-function-keyword` |
| `FUNCTION` with a name and no `(`, with a string, or with no name | Code 62 | `insert-function-name-without-call`, `insert-function-string-name`, `insert-function-without-name-select-body` |
| No table, or no name after the `.` | Code 62 | `insert-missing-table`, `insert-missing-name-after-dot`, `insert-name-missing-after-dot-string` |
| A keyword or a number where the name of a setting belongs, or `values`, `select`, `with` or `format` as the value of an ordinary setting | Code 62 | `insert-settings-{trailing-comma,format-as-name,values-as-name}`, `insert-setting-without-name`, `insert-settings-value-word-{values,select,with,format}` |
| `FROM INFILE 'x' FORMAT CSV`, then data | Code 62 | `insert-from-infile` |
| A table as a query parameter, `{t:Identifier}` | Parsed the text, a column named `format` included. Code 456, the parameter is not set | `insert-table-parameter-{values,format-data,column-named-format}` |
| A table named `input` with a column list | A table, which does not exist: code 60 | `insert-table-named-input` |

## Data after VALUES

Rules: [Data after VALUES](format.md#data-after-values).

### Rule 5: find the data

| The text | What the server did | Probes |
| --- | --- | --- |
| A SELECT from the table function `values(...)` | Stored its rows. The server reads no data after `VALUES` in it | `insert-select-from-values-function` |
| The same, and a table named `values`, with a statement after it | Read the whole text as SQL, with two statements | `insert-select-from-values-function-then-statement`, `insert-into-table-named-values-then-statement` |
| `INSERT INTO values VALUES ('tv')` | A table named `values`. Stored `tv` | `insert-into-table-named-values` |
| A table `` `values` ``, with a statement after it. A quoted name is no keyword, so the splitter accepts it | Two statements | `insert-into-quoted-table-named-values-then-statement` |
| `VALUES` before the first `INSERT`, which does not count, alone and with a statement after it | Stored the row. Two statements | `values-word-before-insert`, `values-word-before-insert-then-statement` |
| `VALUES` after the setting `param_x = VALUES`, and in a table function | Stored `b`. The table function, `null`, keeps no row | `insert-settings-parameter-value-values`, `insert-function-values` |
| `PARTITION BY s VALUES (1)` in a table function | Code 48, not supported by that function | `insert-function-partition-by-values-data` |

### Rule 5a: the last statement

What the server did with a statement after the data, in one request:

| The text | What the server did | Probes |
| --- | --- | --- |
| `VALUES ('a'); garbage` | Stored `a`, and ignored the rest | `values-text-after-semicolon` |
| `WITH 1 AS x INSERT ...` | Stored `a`, and ignored the rest | `with-insert-then-statement` |
| `EXPLAIN AST INSERT ...`, also in parentheses | 200. It read neither the data nor the rest | `explain-insert-values-then-statement`, `explain-ast-parenthesized-insert-values-then-statement` |
| `INSERT ... SELECT` and then `PARALLEL WITH INSERT ... VALUES` | Code 62 | `parallel-with-after-select-then-statement` |
| `INSERT ... VALUES` and then `PARALLEL WITH INSERT ... SELECT` | Code 27, the data cannot be parsed | `parallel-with-before-values-then-statement` |
| `CREATE HANDLER ... AS INSERT ...`, and an INSERT in parentheses | Code 62 | `create-handler-then-statement`, `parenthesized-insert-then-statement` |

**Why the splitter cannot follow the value readers.** The server reads the data by the type of each column. Two types show how far its readers are from any lexer:

- A `Dynamic` column reads a value in brackets as raw text, up to the matching bracket of its own kind. `INSERT INTO d VALUES ([)); SELECT 2; SELECT [1]])` is one row, `[)); SELECT 2; SELECT [1]]` (`bracket-field-holds-semicolons`). A splitter that cut at each `;` would make three statements of it. The server refuses the first of them, `INSERT INTO d VALUES ([))` (`bracket-field-first-piece`: code 62), but not when it answers before it parses. The next part would then run as a statement. The whole text, sent with asynchronous inserts that do not wait, was stored as one row (`async-insert-cut-then-statement`). After `EXPLAIN AST`, it was answered with 200 (`explain-insert-cut-then-statement`).
- A `Date` column reads a `'` and a `;` between its parts as delimiters. `('2020'01-01')` stores 2020-01-01 (`date-quote-delimiter`), and `('2020'01;01'), ('2020'01;01')` stores two rows (`date-semicolon-delimiter`). The first part of a cut there, `('2020'01`, is refused (`date-semicolon-delimiter-first-piece`: code 62).

A splitter that followed the reader of every column type would be a copy of the server. Rule 5a needs none of them. Nothing is sent after the data in its section, whatever the wrapper, the settings and the types of the columns. The statements before the data hold neither data after `VALUES` nor data after `FORMAT`, so the lexer cuts them where the server does.

### For features that send statements

The last statement of a section can end inside a value that the server reads whole. In `INSERT INTO d VALUES ([)); -- ])` the splitter cuts at the `;`, and only a comment follows. So the runner sends `INSERT INTO d VALUES ([))`. These probes hold a value that is cut short like that one, `VALUES ([)`:

| How it was sent | What the server did | Probes |
| --- | --- | --- |
| With the settings of the captured server, or with `async_insert=1` in the request | Code 62, through `WaitForAsyncInsert` | `cut-bracket-no-settings`, `cut-bracket-request-async-wait` |
| With `async_insert=0` in the request, or in the statement's own `SETTINGS` | Code 62, through `ValuesBlockInputFormat` | `cut-bracket-request-sync`, `cut-bracket-clause-sync-request-async-pair` |
| With asynchronous inserts that do not wait, set in the request or in the statement | 200. Stored nothing | `cut-bracket-request-async-pair`, `cut-bracket-clause-async-pair`, `cut-bracket-clause-async-pair-request-sync` |
| After `EXPLAIN AST`, `EXPLAIN SYNTAX`, `EXPLAIN PIPELINE` or `EXPLAIN AST WITH ...` | 200. The data is never parsed | `explain-{ast,syntax,pipeline,ast-with}-insert-cut` |
| After `EXPLAIN`, `EXPLAIN PLAN` or `EXPLAIN ESTIMATE` | Code 80, only SELECT is supported | `explain-{plain,plan,estimate}-insert-cut` |
| After `EXPLAIN QUERY TREE` | Code 62 | `explain-query-tree-insert-cut` |
| After `WITH`, `PARALLEL WITH` or `CREATE HANDLER` | Code 62 | `with-insert-cut`, `parallel-with-after-select-cut`, `create-handler-insert-cut` |

A request setting overrides the profile, and the statement's own `SETTINGS` overrides the request (`cut-bracket-clause-async-pair-request-sync`, `cut-bracket-clause-sync-request-async-pair`).

Nothing runs after such a statement. But a server that answers before it parses answers success, so a statement that was cut short can be recorded as done.

## Rule 5b: a semicolon in the data after VALUES

Rules: [Rule 5b](format.md#rule-5b-a-semicolon-in-the-data-after-values).

### A server reads a ; otherwise than the splitter

In each of these texts, the server read a `;` otherwise than the splitter does. Where it stopped at the `;`, it answered 200, stored the rows before it and ignored the rest, such as `; SELECT 2; (`.

| The text | What the server did | Probes |
| --- | --- | --- |
| A `;` in a quoted name, a `--` comment, a heredoc or a typographic string inside the brackets of a `Dynamic` value | Read the opening mark as plain text, ended the value at its bracket, and stopped at the `;` | `swallow-dynamic-{double-quote-name,backtick-name,dash-comment,heredoc,typographic-string,typographic-name}` |
| A `;` in a block comment that nests, between the rows | Ended the comment at the first `*/`, and stopped at the `;` | `swallow-nested-block-comment`, `swallow-nested-block-comment-dynamic` |
| `(["'"]), (']); SELECT 2; ')` in a `Dynamic` column | Read the `'` in the name as the start of a string, so the quotes paired otherwise than for the splitter. Stored one row, `["'"]), (']`, and stopped at the `;` that the splitter reads inside a string | `swallow-dynamic-quote-in-double-quote-name` |
| The same through a backtick name, a `--` comment, a heredoc, a typographic string and a typographic name | Stored one row, and stopped at the same `;` | `swallow-dynamic-quote-in-{backtick-name,dash-comment,heredoc,typographic-string,typographic-name}` |
| `('2020'01-01'); SELECT 2; SELECT '` in a `Date` column | Read the quotes as delimiters. Stored 2020-01-01, and stopped at the `;` that the splitter reads inside a string | `swallow-date-quote-delimiter` |
| `('\x'), ('); SELECT 2; (')` in a `String` column | Took the `'` after `\x` into the escape. Stored one row, and stopped at the `;` that the splitter reads inside a string | `swallow-hex-escape` |
| `([)) -- ]); SELECT 2; ('x')` in a `Dynamic` column, and the same with a block comment | Counted only the kind of bracket that opened its value, so it ended the value at the `]` after the comment mark. Stored one row, `[)) -- ]` or `[)) /* ]`, and stopped at the `;` that the splitter reads inside a comment | `swallow-dynamic-bracket-mismatch-then-{dash,block}-comment` |
| `([; -- ])` in a `Dynamic` column. The splitter would end the statement inside the value | Stored `[; -- ]` | `values-semicolon-inside-brackets` |
| ``([`]), ('x') -- `; SELECT 2``, and the same with `"`. The splitter reads a name that runs over the rows, and then a `;` inside brackets | Read a `--` comment there, with the `;` in it. Stored both rows | `dynamic-{backtick,double-quote}-inside-brackets-then-comment` |

**Counterexamples.** These texts are close to the shapes above, and the server refused them.

| The text | What the server did | What the splitter does | Probes |
| --- | --- | --- | --- |
| `(["'"]), ('); SELECT 2; ')`, and the same with backticks | Code 47, an unknown name | Rule 5b, for the `;` in the string | `counterexample-{double-quote,backtick}-name-then-string` |
| `('a') /* x /* y */ ($$; SELECT 2; $$) */` | Code 27, the data cannot be parsed | Rule 5b, for the `;` in the comment | `counterexample-nested-block-comment-heredoc` |

### Text that a server reads as the splitter does

| The text | What the server did | Probes |
| --- | --- | --- |
| A `'` string with a `;`, a doubled quote or an escaped quote | Stored as the splitter reads it | `values-string*`, `dynamic-string-*`, `dynamic-doubled-quote-inside-brackets` |
| A heredoc or a typographic string with a `;` as a whole value | Stored the text in it | `values-typographic-string`, `values-heredoc-{empty-tag,tag}`, `dynamic-typographic-string`, `dynamic-heredoc` |
| `(["a;b"])` in a `Dynamic` column | Stored `["a;b"]` as plain text | `dynamic-double-quote-name-inside-brackets` |
| `(['\x'])`, `('y')` and `(['z'])` in a `Dynamic` column | Kept `\x` as it is written. Stored the three rows | `dynamic-escape-inside-brackets` |
| `('\X'), ('); SELECT 2; (')`. `\X` is no escape | Stored `); SELECT 2; (` and `\X` | `values-uppercase-escape-semicolon-in-string` |
| A comment in a row, with neither a `;` nor a `'` in it | Stored every row | `values-{block,dash}-comment-inside-row` |
| A quoted function name, and a quoted name in a subquery | Stored every row | `values-{backtick,double-quote}-function-name`, `values-quoted-name-in-subquery` |
| A quoted name as a value | An unknown name: code 47 | `values-{backtick,double-quote}-name` |
| A `'` in a comment before `VALUES`, in a comment after the `;` that ends the statement, or in a SELECT | Stored every row | `insert-comment-with-quote-before-values`, `insert-values-comment-with-quote-after-semicolon`, `insert-select-quote-in-name-and-comment` |

In these places between the rows, a server read a `--` comment and a block comment that does not nest as the splitter does, whatever they held:

| The text | What the server did | Probes |
| --- | --- | --- |
| A `--` comment with a `;` or a `'`, before the first row | Stored every row | `values-dash-comment-{semicolon,quote}-before-rows` |
| A `--` comment with a `;`, a `'`, both or neither, between the rows | Stored every row, in a `String`, a `Dynamic` and a `Date` column | `values-dash-comment-{semicolon,quote,marks}-between-rows`, `values-dash-comment-between-rows`, `values-dash-comment-marks-after-comma`, `dynamic-dash-comment-marks-between-rows`, `date-dash-comment-marks-between-rows` |
| A `--` comment with a `;` or a `'`, after the last row | Stored every row | `values-dash-comment-after-row`, `values-dash-comment-quote-after-last-row` |
| A block comment with a `;`, a `'`, both or neither, before the first row or between the rows | Stored every row | `values-block-comment-{between-rows,semicolon,quote-between-rows,marks-before-rows}`, `dynamic-block-comment-marks-between-rows` |

Rule 5b still refuses each of these texts whose data holds a `;` other than the one that ends the statement, because the splitter does not know the column.

### Text between the rows that the server refuses

The server stored nothing for these. Rule 5b refuses the ones that hold a `;`.

| The text | What the server did | Probes |
| --- | --- | --- |
| A block comment after the last row | Code 62, "Unterminated block comment" | `values-block-comment-{at-end,marks-after-last-row}` |
| A `//` or a `#` comment | Code 27, the data cannot be parsed | `values-{slash,hash}-comment`, `values-{slash,hash}-comment-{semicolon,marks-between-rows}` |
| A comma after a comment that follows a row | Code 27: it takes no comma there | `values-dash-comment-semicolon-then-row`, `dynamic-dash-comment-after-row-then-comma` |
| A heredoc, a quoted name or a typographic string | Code 27 | `values-{heredoc,backtick-name,double-quote-name,typographic-string,typographic-name}-marks-between-rows` |
| A block comment that nests and holds neither a `;` nor a `'` | Code 27 | `values-nested-block-comment-without-marks`, `swallow-nested-block-comment-then-heredoc` |

### The way around

What the server did with a hex escape in a `'` string, which is the way around rule 5b:

| The text | What the server did | Probes |
| --- | --- | --- |
| `\x` with two digits | The character. `'a\x3Bb'` is the text `a;b` | `values-hex-escape`, `values-hex-escape-two`, `values-hex-escaped-semicolon` |
| `\\x`, an escaped backslash and an `x` | A backslash and an `x` | `values-escaped-backslash-then-x` |
| `\X` | No hex escape. Stored `\X41` as it is written, so the escape needs a lowercase `x` | `values-uppercase-escape` |

### Text with no ; that a server reads otherwise

These texts hold no `;` except the one that ends the statement, if there is one, so rule 5b does not refuse them. A server reads each of them otherwise than the splitter does.

| The text | What the server did | Probes |
| --- | --- | --- |
| `INSERT INTO d VALUES (["]), -- "]), ('z')`. The splitter reads the quoted name `"]), -- "` where the server reads a `--` comment after the first row | Stored `["]` and answered 200, so the row `('z')` was lost without a message | `dynamic-double-quote-then-comment-between-rows` |
| A block comment that nests, between the rows, with the row `('m2')` in its outer part | Ended the comment at the first `*/`. Stored `m1` and `m2`, so a row that the splitter reads inside the comment was stored | `values-block-comment-nested` |
| A heredoc, a typographic string, a typographic name, a `--` comment or a backtick name that the splitter reads as one token over three rows, as in ``([`]), ('x'), ([`])`` | Read the opening mark as raw text in its value. Stored three rows, `('x')` among them | `dynamic-{heredoc,typographic-string,typographic-name,dash-comment,backtick}-inside-brackets` |
| `('\x'), ('), ('b')` in a `String` column | Took the `'` after `\x` into the escape and stored two rows, the second one `b`. The splitter refuses the text with `unclosed-string`, because its last string is not closed | `values-hex-escape-swallows-quote` |

One more text, whose only `;` ends the statement for the splitter, is read differently because of the brackets, and rule 5a refuses it. In `dynamic-mixed-brackets-then-comment`, the server stored one row, `[)) -- '` with `']` on the next line, and read `; SELECT 2` inside a comment. The splitter counts `([))` as a closed row, so it reads a comment after it, then the string `'])  -- '`, and cuts at the `;`. A statement follows, so the file is refused.

A column type whose reader was not captured can read the data otherwise too. [Rule 5a](format.md#data-after-values) says what still holds.

### Text with no ; that a server refuses

| The text | What the server did | Probes |
| --- | --- | --- |
| A string directly followed by a letter, a digit, `_`, `$` or a heredoc, in a `String` column | Code 62 | `string-followed-by-{letter,digit,underscore,dollar,heredoc}` |
| `('\x'), ('a')` and `('\x4')` in a `String` column | Code 62: it cannot parse the value | `values-incomplete-hex-escape`, `values-incomplete-hex-escape-one-digit` |
| `('\x'), ('), ('b')` in a `Dynamic` column | Code 62 | `dynamic-incomplete-hex-escape-swallows-quote` |
| `('\X'), ('), ('b')` | Code 62. `\X` is no escape, so the string ends where the splitter ends it | `values-uppercase-escape-does-not-swallow` |
| A heredoc that fills a row, and a `--` comment after a word, in a `Dynamic` column | Code 62 | `dynamic-heredoc-fills-row`, `dynamic-dash-comment-after-word` |
| The text of `values-block-comment-nested` after `SETTINGS VALUES` | Code 62 | `insert-settings-values-as-name` |

## Session statements

Rules: [Session statements](format.md#session-statements).

Each probe here is one request with no session. One request cannot show that a statement has no effect on the next request, and [Session statements](format.md#session-statements) names the source of that fact for each form.

| The text | What the server did | Probes |
| --- | --- | --- |
| `USE system`, also in lowercase and after a block comment or a line comment | 200 | `session-use`, `session-use-{lowercase,after-block-comment,after-line-comment}` |
| `SET max_threads = 1`, also in lowercase, and `SET ROLE DEFAULT` | 200 | `session-set`, `session-set-lowercase`, `session-set-role` |
| `SET DEFAULT` with nothing after it | Code 115, an unknown setting `DEFAULT` | `session-set-default-without-role` |
| `SET DEFAULT ROLE` with a quoted name in place of `DEFAULT` or of `ROLE` | Code 62 | `session-set-quoted-default`, `session-set-default-quoted-role` |
| `CREATE TEMPORARY TABLE`, also in lowercase and with a comment between the words, and `CREATE OR REPLACE TEMPORARY TABLE` | 200 | `session-create-temporary-table`, `session-create-temporary-table-{lowercase,comment-between-words}`, `session-create-or-replace-temporary-table` |
| `SET DEFAULT ROLE NONE TO` a user that does not exist, also in lowercase and with white space and comments between the words | Read the statement and answered code 192, an unknown user | `session-set-default-role`, `session-set-default-role-{lowercase,white-space-and-comments}` |
| `use`, `set` and `temporary` as names of columns and aliases | 200, with the three values | `session-words-as-names` |
| The words in a string and in a comment | 200, with the text of the string | `session-words-in-string-and-comment` |
| `USE` or `TEMPORARY` in backticks where the keyword stands | Code 62 | `session-quoted-use`, `session-create-quoted-temporary` |
