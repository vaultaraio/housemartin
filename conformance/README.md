# The conformance suite

Test cases written as data, so that an implementation in any language can run them. If you write a port of housemartin, run every case here against it. The rules the cases check are in [the format document](../docs/format.md). This is format version 1, a draft that may change until the first release.

## Layout

```
conformance/
  README.md          this file
  read/              cases for reading a source and its settings
    <case-name>/
      source/        the files of the source, if it has any
      expected.json  the result a correct implementation gives
  checksum/          cases for the checksum of each migration
    <case-name>/
      source/        the files of the source
      expected.json  the checksum of each migration
  statements/        cases for the up, the down and the statements of each migration
    <case-name>/
      source/        the files of the source
      expected.json  the statements of the up and of the down of each migration, or the error
  ledger/            cases for reading the rows of a ledger
    <case-name>/
      ledger.json    the rows of the ledger
      expected.json  the state of the ledger, or the error
  plan/              cases for the plan of an up, of a down, of an adopt and of a rebuild
    <case-name>/
      source/        the files of the source, in a case of an up, an adopt or a rebuild that has any
      ledger.json    the rows of the ledger
      command.json   the command
      expected.json  the plan, or the error
  listing/           cases for the listing of every migration
    <case-name>/
      source/        the files of the source, if it has any
      ledger.json    the rows of the ledger
      expected.json  the listing
  parse-check/       cases for the text of a statement without its data
    <case-name>/
      statement.json the text of one statement
      expected.json  that text without its data, or null
  resolve/           cases for the statement that a resolve may name
    <case-name>/
      ledger.json    the rows of the ledger
      command.json   the statement
      expected.json  the name of its migration, or the error
  captures/          what a real server did with SQL texts
    probes.json      the SQL that was tried, and what the splitter must do with it
    answers.json     the server's answers, with its version and the date
```

A case is one folder. Nothing else may sit in `conformance/` or in a case folder, and nothing but the two files may sit in `captures/`. A case folder in `ledger/` holds exactly `ledger.json` and `expected.json`. A case folder in `plan/` holds `ledger.json`, `command.json`, `expected.json` and, for an up, an adopt or a rebuild with files, `source/`. A case folder in `listing/` holds `ledger.json`, `expected.json` and, when the source has files, `source/`. A case folder in `parse-check/` holds exactly `statement.json` and `expected.json`. A case folder in `resolve/` holds exactly `ledger.json`, `command.json` and `expected.json`. The Rust test fails on a stray file, such as a `.DS_Store` that Finder writes, and names it. That is on purpose: a case that is not read is a case that does not protect anyone.

## The input of a case

This holds for the cases in `read/`, `checksum/` and `statements/`, and for `source/` in `plan/` and in `listing/`. The input of a case in `ledger/` is [its rows](#the-input-of-a-case-in-ledger), a case in `plan/` has [its own parts](#the-input-of-a-case-in-plan), a case in `listing/` has [a source and a ledger](#the-input-of-a-case-in-listing), a case in `parse-check/` is [one statement](#the-cases-in-parse-check), and a case in `resolve/` is [a ledger and a statement of it](#the-cases-in-resolve).

The input is the set of every file under `source/`, each with its name and its bytes.

- Walk `source/` and every folder in it, at any depth.
- A file's name is its path relative to `source/`, with `/` between the parts, on every operating system. A file in a subfolder therefore has a `/` in its name.
- Give every file, `housemartin.toml` included. The implementation finds the settings file by its name. Do not treat that file in a special way when you build the input.
- If `source/` does not exist, the source has no files. Git cannot hold an empty folder, so a case with no files has no `source/` folder.
- The input is a set of names, each used once. An implementation that takes a list must give the same result for the files in any order.

## The expected result of a case in `read/`

`expected.json` of a case in `read/` holds one JSON object with one key.

`ok` means the source is valid. Its value holds the settings and the migrations in version order:

```json
{
  "ok": {
    "settings": {
      "format": 1,
      "numbering": "counter",
      "one_statement_per_migration": false,
      "ledger_database": "housemartin"
    },
    "migrations": [
      { "version": 1, "name": "create_trades", "file": "0001_create_trades.sql" }
    ]
  }
}
```

The bytes of each migration are the bytes of its file in `source/`. The implementation must return them unchanged.

`error` means the source is refused. Its value holds `kind`, the stable error kind, and the details of that kind. The kinds and their details are in the format document.

```json
{ "error": { "kind": "duplicate-version", "version": 7, "files": ["0007_a.sql", "7_b.sql"] } }
```

The text of an error message is not compared, because messages are for people.

## The expected result of a case in `checksum/`

The source of a case in `checksum/` is always valid. `expected.json` lists every migration of the source in version order, with its file name and its checksum:

```json
{
  "migrations": [
    {
      "file": "0001_lf.sql",
      "checksum": "2c864cf522252455a89c2825dc9090fc98de95b61acab78abb48e4a8b4b06dce"
    }
  ]
}
```

The checksum is 64 lowercase hexadecimal characters. The implementation must give exactly this list, with the same files in the same order. It must also still return the bytes of each migration unchanged: the bytes are the bytes of the file in `source/`, not its text.

### How a case gets its expected checksum

A tool other than housemartin makes every expected checksum, never the code under test. A case that the code under test made would only check that the code agrees with itself. Every case here was made with this command, which turns the file into its text and hashes the text:

```sh
perl -0777 -pe 's/\A\xEF\xBB\xBF//; s/\r\n?/\n/g' FILE | shasum -a 256
```

Each value was confirmed by running `openssl dgst -sha256` on the same text.

## The expected result of a case in `statements/`

`expected.json` of a case in `statements/` holds one JSON object with one key, as in `read/`. A case only shows the up, the down and their statements, so it does not repeat the settings, the versions and the names, which the cases in `read/` cover.

`ok` lists every migration of the source in version order, with its file name, `up` and `down`. `up` holds the text of each statement of the up, in the order they stand in the file. `down` is either the string `"irreversible"`, or an object `{"statements": [...]}` that holds the text of each statement of the down. The two shapes differ on purpose: an irreversible migration is not a down with no statement, and a down always has at least one statement.

```json
{
  "ok": {
    "migrations": [
      {
        "file": "0001_create_trades.sql",
        "up": ["CREATE TABLE trades (id UInt64) ENGINE = Memory", "SELECT 1"],
        "down": { "statements": ["DROP TABLE trades"] }
      },
      { "file": "0002_drop_old.sql", "up": ["DROP TABLE old"], "down": "irreversible" }
    ]
  }
}
```

`error` means the source is refused, as in `read/`: its value holds `kind` and the details of that kind. Every error in the text of a migration has the details `file` and `line`, and `unexpected-character` also has `character`, such as `U+1680`. A line counts from the start of the file, also in the down.

```json
{ "error": { "kind": "unclosed-string", "file": "0001_a.sql", "line": 3 } }
```

An INSERT with data after `VALUES` is the last statement of its section in a case that is accepted, because no statement may follow it in that section. So a case with several such INSERTs, such as `insert-values`, has one migration file for each of them.

## The input of a case in `ledger/`

`ledger.json` holds one JSON object with the key `rows`, a list of rows. An empty ledger is `{ "rows": [] }`.

```json
{
  "rows": [
    { "seq": 1, "kind": "started", "format": 1, "version": 1, "name": "create_trades", "section": "up", "position": 1, "text": "CREATE TABLE trades (id UInt64) ENGINE = MergeTree ORDER BY id" },
    { "seq": 2, "kind": "refused", "format": 1, "version": 1, "name": "create_trades", "section": "up", "position": 1 }
  ]
}
```

The keys of a row are the names of the [columns that a rule reads](../docs/format.md#what-is-read): `seq`, `kind`, `format`, `version`, `name`, `section`, `position`, `text`, `checksum`, `down` and `ran`, and no other. `seq`, `format`, `version` and `position` hold JSON numbers, `down` holds a list of strings, `ran` holds `true` or `false`, and the other keys hold strings. A key that is absent holds the default of its type, as an unused column does in the table: 0, the empty string, the empty list or `false`. This holds for every key, `seq`, `kind` and `format` included.

Give the implementation the rows twice, once in the order of the file and once in reverse. Both must give the expected result.

## The expected result of a case in `ledger/`

`expected.json` holds one JSON object with one key, as in `read/`. `ok` means the ledger is accepted. Its value lists the migrations of [the state](../docs/format.md#the-state-of-a-ledger) in ascending order of version. It also holds `disposable`, `true` when the target is disposable. A case may leave that key out when it is `false`:

```json
{
  "ok": {
    "migrations": [
      {
        "version": 1,
        "name": "create_trades",
        "applied": null,
        "partly_applied": false,
        "partly_reverted": false,
        "attempt": [
          {
            "section": "up",
            "position": 1,
            "state": "to-send-again",
            "text": "CREATE TABLE trades (id UInt64) ENGINE = MergeTree ORDER BY id"
          }
        ]
      }
    ]
  }
}
```

- `applied` is `null` for a pending migration. For an applied one it is `{ "checksum": "...", "down": ["DROP TABLE trades"] }`, with `"down": []` when the migration is irreversible.
- `partly_applied` and `partly_reverted` are `true` or `false`. At most one of them is `true`, because a migration is either pending or applied.
- `attempt` lists the statements of the attempt, the up before the down and each by position. It is `[]` when the attempt holds no statement.
- `state` is `done`, `to-send-again` or `waiting-for-a-person`.
- `text` is `null` when the statement has no text.

Every other key is written in every case.

`error` means the ledger is refused. Its value holds `kind` and the details of that kind, which are in the format document:

```json
{ "error": { "kind": "bad-row", "seq": 3 } }
```

## The input of a case in `plan/`

A case in `plan/` asks for [the plan](../docs/format.md#the-plan) of one command.

- `ledger.json` holds the rows of a ledger, in the form of [the cases in `ledger/`](#the-input-of-a-case-in-ledger). Read it into the state of the ledger. It is always a ledger that the format accepts.
- `command.json` holds one JSON object with one key, `up`, `down`, `adopt` or `rebuild`:

```json
{ "up": {} }
{ "up": { "to": 2 } }
{ "down": { "count": 1 } }
{ "down": { "to": 0 } }
{ "adopt": { "to": 2 } }
{ "rebuild": {} }
```

  The value of `up` is an object that is empty or holds `to`. The value of `down` is an object with exactly one key, `count` or `to`. The value of `adopt` is an object with exactly one key, `to`. The value of `rebuild` is an empty object. Each number is a JSON number up to 18446744073709551615, and `count` is at least 1.
- `source/` holds the source of an up, an adopt or a rebuild, with its files as in `read/`. It is absent when the source has no file. The source is always one that the format accepts. A case of a down holds no source, because a down takes none.

## The expected result of a case in `plan/`

`expected.json` holds one JSON object with one key, as in `read/`. `ok` means that the command is accepted. Its value is the plan. For an up:

```json
{
  "ok": {
    "migrations": [
      {
        "version": 1,
        "name": "create_trades",
        "statements": [
          { "position": 2, "text": "ALTER TABLE trades ADD COLUMN note String" }
        ],
        "closing_row": {
          "kind": "applied",
          "checksum": "4deecc2aa7abb136b72c1864d98b5b2a1be72ce9579d9f01f6e719ee3e2c94b7",
          "down": ["ALTER TABLE trades DROP COLUMN note", "DROP TABLE trades"]
        }
      }
    ],
    "ahead": []
  }
}
```

- `migrations` holds the migrations of the plan in the order in which they are carried out: ascending version for an up or an adopt, descending version for a down.
- `statements` holds the statements to send, in ascending position. It is `[]` when only the closing row is left, for an irreversible migration in the `down` of a rebuild, and in every migration of an adopt.
- `closing_row` of an up has `kind` `applied`, the `checksum` of the file and `down`, which is `[]` when the migration is irreversible. That of a down is `{ "kind": "reverted" }`. That of an adopt has `kind` `adopted`, with the `checksum` and the `down` that the `applied` row of an up would have.
- `ahead` holds the versions of the applied migrations that have no file in the source, in ascending order. The plan of an up or an adopt always has it, and the plan of a down never does.

A rebuild has [two plans](../docs/format.md#the-plans-of-a-rebuild), so its `ok` holds `down`, in the form of the plan of a down, and `up`, in the form of the plan of an up:

```json
{ "ok": { "down": { "migrations": [] }, "up": { "migrations": [], "ahead": [] } } }
```

Every key is written in every case, apart from `ahead` in a down. A checksum in a case comes from [the command for checksums](#how-a-case-gets-its-expected-checksum), never from the code under test.

`error` means that the command is refused. Its value holds `kind` and the details of that kind, which are in the format document:

```json
{ "error": { "kind": "done-statement-changed", "version": 1, "position": 2 } }
```

## The input of a case in `listing/`

A case in `listing/` asks for [the listing](../docs/format.md#the-listing) of a source and a ledger.

- `ledger.json` holds the rows of a ledger, in the form of [the cases in `ledger/`](#the-input-of-a-case-in-ledger). Read it into the state of the ledger. It is always a ledger that the format accepts.
- `source/` holds the source, with its files as in `read/`. It is absent when the source has no file. The source is always one that the format accepts.

## The expected result of a case in `listing/`

A listing never fails, so `expected.json` has no `ok` and no `error`. It holds one JSON object with the key `migrations`, the entries in ascending order of version:

```json
{
  "migrations": [
    { "version": 1, "name": "create_trades", "file": "0001_create_trades.sql", "state": "applied", "reasons": [], "ahead": false },
    {
      "version": 2, "name": "add_columns", "file": "0002_add_columns.sql", "state": "partly-applied",
      "reasons": [ { "kind": "statement-waiting-for-a-person", "version": 2, "section": "up", "position": 2 } ],
      "ahead": false
    },
    { "version": 3, "name": "create_quotes", "file": "0003_create_quotes.sql", "state": "pending", "reasons": [], "ahead": false }
  ]
}
```

- `file` is the name of the file, as given, or `null` when the source holds no file.
- `state` is `applied`, `partly-reverted`, `partly-applied` or `pending`.
- `reasons` is a list, `[]` when there is none. A reason has the form of the `error` of a case in `plan/`: `kind` and the details of that kind.
- `ahead` is `true` or `false`.

Every key is written in every case.

## The cases in `parse-check/`

A case asks for [the text of a statement without its data](../docs/format.md#data-after-values), which the parse check of a run uses. `statement.json` holds one JSON object with the key `text`, the text of one statement:

```json
{ "text": "INSERT INTO t (id) VALUES (1)" }
```

`expected.json` holds one JSON object with the key `without_data`. Its value is the text up to and including the word `VALUES`, or `null` when the statement holds no data after `VALUES`. The key is always written.

```json
{ "without_data": "INSERT INTO t (id) VALUES" }
```

The text of a case need not be valid SQL.

## The cases in `resolve/`

A case asks [whether a statement can be resolved](../docs/format.md#which-statement-can-be-resolved).

- `ledger.json` holds the rows of a ledger, in the form of [the cases in `ledger/`](#the-input-of-a-case-in-ledger). Read it into the state of the ledger. It is always a ledger that the format accepts.
- `command.json` holds one JSON object with one key, `resolve`. Its value holds the three values that name a statement: `version` and `position` are JSON numbers, and `section` is `up` or `down`. A case holds no resolution, because the rule is the same for both.

```json
{ "resolve": { "version": 1, "section": "up", "position": 2 } }
```

`expected.json` holds one JSON object with one key, as in `read/`. `ok` means that the statement can be resolved. Its value holds `name`, the name of the migration as the state holds it:

```json
{ "ok": { "name": "create_trades" } }
```

`error` means that it cannot. Its value holds `kind` and the three values, as they were given:

```json
{ "error": { "kind": "statement-not-resolvable", "version": 1, "section": "up", "position": 3 } }
```

## The captures

`captures/` holds the evidence for the rules on statements. No document states how a server reads every text, and a rule without evidence is only a guess. So each rule that depends on how a server reads a text has probes: SQL texts that were sent to a real server, each with its answer. [docs/captures.md](../docs/captures.md) names the probes behind each rule and says what the server did.

### `probes.json`

A person writes this file. It ends with the `sweep`, one request that asks the server how it reads every code point that is a control character or is not ASCII. Before that stand the probes, and each has these fields:

| Field | Holds |
| --- | --- |
| `name` | The name of the probe |
| `sql` | The SQL, sent as the whole body of the request. It holds no CR and does not start with a byte-order mark, so the splitter reads exactly the bytes that the server got. |
| `splitter` | What the splitter must give for that SQL as the whole down of a migration, as [the test of the captures](#the-test-of-the-captures) says: `{"statements": [...]}`, or `{"error": {...}}` in the form of `expected.json` |
| `table` | `true` if the probe runs in a scratch database with six small tables |
| `rows` | With `table` only: the rows that the tables must hold afterward, sorted, after the server has written every asynchronous insert that it still held |
| `request_settings` | Request settings by name, as in `{"async_insert": "1"}`, if the probe needs any. They are sent in the URL of the request. |
| `answer_status`, `answer_code`, `answer_contains` | Claims about the answer, if the probe makes any: its HTTP status, its error code, and texts that its body must hold |

Apart from `request_settings`, a probe is sent with the settings of the captured server's own profile. So the answers depend on that profile as well as on the version. A `SETTINGS` clause in the `sql` overrides the request settings, as it does on a real server.

### `answers.json`

Only the capture command writes this file. It holds the server's version, the date of the capture, the answer to the sweep, and for each probe:

- the SQL and the request settings that were sent,
- the HTTP status, the error code and the body of the answer,
- the server's own tokens for the SQL, from its function `tokenizeQuery`,
- the rows, for a probe with `table`.

The headers of the answer are not kept, because they carry the machine's host name.

### The test of the captures

The test gives each probe to the splitter as the whole down of a valid migration. It writes the two lines `SELECT 1;` and `-- housemartin:down`, and then the SQL of the probe, as the file `0001_probe.sql`. The statements of the down are the statements that `splitter` expects. The line of an error counts from the first line of the SQL of the probe, so it is the line of the whole file minus 2. A probe with no statement gives the error `empty-down` on line 2, which stands for an empty list of statements. The sweep reads its texts the same way.

The test `the_splitter_agrees_with_every_capture` needs no server. It fails if a probe has no answer, if an answer is for other SQL or other request settings than its probe, or if the splitter disagrees with `splitter`, with the tokens of the server or with the sweep. It also fails if a claim about the answer does not hold, if the server gave a type of token that the test does not know, or if a file has an unknown field.

The server's tokens cannot confirm every refusal, because some refused texts are valid tokens for the server. Such a probe needs a claim about the answer, or `rows`. So does a probe with a hex or binary literal that holds anything but digits, such as `x'4;1'`: the server reads it as one error token that runs to the end of the text.

### How to capture again

Start a throwaway server, set `CLICKHOUSE_HOST` and `CLICKHOUSE_HTTP_PORT`, and run `just capture`. Never point it at a shared or a production server.

The command makes a scratch database named `housemartin_capture`, refuses to run if that database exists, and drops it at the end. After each probe with `table` it runs `SYSTEM FLUSH ASYNC INSERT QUEUE`, so that an insert that the server answered before it parsed the data is written, or has failed, before the rows are read. The command is not part of `just check` or `just ci`.

## Things a port must get right

- A version is an unsigned 64-bit whole number. Never read it as a floating-point number: `18446744073709551615` must come out exactly.
- An integer in `housemartin.toml` must fit in 64 bits with a sign, wherever it is in the file. Some TOML readers accept a larger one, so check the range yourself.
- A case checks the first error only. The format document gives the order of the checks, and the cases whose names start with `order-` pin it.
- A file named `housemartin.toml` in other ASCII letter case, such as `Housemartin.toml`, is refused with `bad-settings-file-name`, not ignored. Fold only ASCII letters when you compare the name. A case holds `houſemartin.toml`, with a long s `ſ`, and expects it to be ignored: a Unicode case fold turns `ſ` into `s` and would refuse that name by mistake.
- The checksum is the SHA-256 of the UTF-8 bytes of the text of a migration, not of the bytes of the file and not of UTF-16 code units. Read the file as bytes: a reader in text mode may change the line endings or drop the byte-order mark by itself.
- Drop one byte-order mark, and only at the very start. A second mark at the start stays, and so does a mark anywhere else.
- Turn only CR and CRLF into LF. U+2028, U+2029 and U+0085 stay: a function that splits text into lines often treats them as line breaks, and would change the checksum.
- Refuse a migration file that is not UTF-8 with `migration-not-utf8`, and refuse it strictly: an overlong form and an encoded surrogate are not UTF-8, and a lenient decoder accepts both. Never guess another encoding. A file in UTF-16 that starts with its byte-order mark is refused, and bytes that are valid UTF-8 are read as UTF-8.
- Decode only migration files. A file that is ignored may hold any bytes.
- A name with a backslash has no case here, because Windows cannot check such a file out. A port must test that rule itself.
- When `housemartin.toml` and a name such as `Housemartin.toml` are both given, the first is the settings file and the second is refused. No case holds both, because macOS and Windows checkouts would merge the two files, so a port must test that rule itself too.
- Do not read all the tokens first and check the rules afterward: a check of one token can come before a lexical error in the next.
- Find a marker with the lexer, not by looking for a line of text: the same line inside a string, a quoted name or a heredoc is no marker. A comment that holds `housemartin:` anywhere, in any ASCII letter case, and is not exactly a marker alone on its line is an error. Never ignore it. Fold only ASCII letters here too: the case `comment-name-long-s` holds the name with a long s `ſ`, and that comment is accepted.
- Find a session statement by the first significant tokens of a statement alone, as whole words without regard to ASCII letter case. A quoted name is not a word, a comment between the words is skipped, and each statement starts afresh. The problem is met at the token that shows it, or at the end of a statement that is only `SET` or `SET DEFAULT`, and its line is the line of the first token of the statement.
- `character` in an `unexpected-character` error is a code point, not a UTF-16 code unit. The case `unexpected-character-supplementary` holds one above U+FFFF.
- In a ledger, `seq` and `version` are unsigned 64-bit whole numbers, like the version of a source.
- Sort the rows of a ledger yourself, by number and never as text, where 10 would come before 2. The result must not depend on the order in which the rows were given. Put the migrations of the state and the statements of an attempt in order by number too.
- Look for a repeated sequence number before you check the rows that have it.
- Check only the columns that a kind uses. A column that it does not use may hold anything.
- Check the checksum of a row character by character. A lenient hexadecimal parser accepts a `+`, white space or uppercase letters, and a test for a digit may accept a digit that is not ASCII.
- The latest row of a statement decides its state, whatever came before it. A `started` row after a `resolved` row makes the statement wait for a person again, and a second `resolved` row replaces the first.
- The checksum and the stored down of an applied migration are those of its latest `applied` or `adopted` row, also when no `reverted` row stands between that row and an earlier one.
- Only a `started` row of the attempt gives a statement its text. A text on a row of another kind is not read, and a `started` row from before the attempt gives none.
- In a plan, compare versions, positions and the N of a command as numbers. `18446744073709551615` must come out exactly. The cases in `plan/` whose names end in `-in-order-of-number` hold versions that sort in another order as text, such as 9 and 10.
- A listing is in ascending order of version, compared as numbers. It holds one `statement-waiting-for-a-person` for each such statement, and one `done-statement-changed` at most, at the lowest position.
- In a listing a pending migration is never ahead. An applied migration with no file is either ahead or has the reason `applied-migration-missing`, never both.
- In a listing the name comes from the ledger when the ledger holds the migration, also when it is pending there.
- The checks of a plan run in a fixed order, and the cases in `plan/` whose names start with `order-` pin it. The checks of the versions, from a changed file to a changed statement, are one pass over the versions, not one pass for each check.
- Compare the text of a done statement with the text in the file byte for byte. Find both a statement of the attempt and a statement of a file by its position, not by its place in the list of the attempt.
- A down never reads the source.
- Find the word `VALUES` of a statement without its data with the lexer, not by searching the text: the same letters in a string, a quoted name, a comment or a heredoc do not count.
- A statement of the other section in an attempt is not looked at by the plan, although the checks for a waiting statement and for a migration that stopped partway look at both sections.
- Only an applied migration puts a target ahead.
- `up --to 0` is refused, because no migration has version 0. `down --to 0` is not.
- An adopt makes every check of `up --to N` first, and only then looks for a partly applied migration, among the migrations of its plan only.
- A resolve may name any statement of the attempt, also one of a down for a pending migration. It does not ask whether the migration is applied.
- A row of a statement from before the attempt names no statement to resolve.
- Version 0 and position 0 name no statement.
- The probes in `captures/probes.json` are test data for a port too: `splitter` is the expected result for each `sql` once the two lines are added, as [the test of the captures](#the-test-of-the-captures) says.

The rules for statements are in [the format document](../docs/format.md#the-statements-of-a-migration), and they are not repeated here.

## Writing a case

- Name the folder for the rule it shows, in lowercase words joined with hyphens.
- In `ledger.json`, write one row on one line, with only the keys that matter to it. In a case that is refused, everything except the problem that the case names must hold, so that it cannot pass for another reason. A case whose name starts with `order-` holds exactly the two problems that it names. End each JSON file with one line feed.
- Work out `expected.json` by hand from the format document, never by running the code under test.
- A migration file in a case in `read/` holds plain ASCII SQL with LF line endings, such as `SELECT 1;`, with a different number in each file, unless the case is about the text. The core decodes every migration file as UTF-8 and hashes its text, so the bytes matter. The files of a case in `checksum/` hold the bytes that their rule needs, and may hold the same text.
- The files under `source/` keep their bytes exactly. `.gitattributes` stops git from converting line endings there, and the commit hooks that fix whitespace skip them. Write such a file with a tool that writes bytes, such as `printf`, and not with an editor.
- The format refuses a file with no [marker](../docs/format.md#the-sections-of-a-migration). So a migration file needs one wherever an implementation reads it to its end: in every accepted case, and in a refused case whose problem is found only after that file, such as `order-lowest-duplicate` in `read/`. Where the case is not about the down, write the line `-- housemartin:irreversible` after the last semicolon.
- Two names in one case must not differ only in letter case, because macOS and Windows checkouts would merge them.
- A `.md` file in a case holds no link, because `just links` reads every Markdown file in the repository.
- A migration file of a case in `statements/` is plain SQL. Write the files of a case about a character with a tool that writes bytes, and keep the file as plain ASCII unless the case is about other characters.
- Add every new error kind to the format document and give it at least one case.

## The Rust test

`crates/housemartin-core/tests/fitness/conformance/` runs every case in `read/`, in `checksum/`, in `statements/`, in `ledger/`, in `plan/`, in `listing/`, in `parse-check/` and in `resolve/`. It reads each ledger of `ledger/` twice: with the rows in the order of the file and in reverse. It also fails if a case is malformed, if a case in `checksum/` or in `statements/` lists no migration, if an error kind has no case, if the source of a case in `plan/` or in `listing/`, or the ledger of a case in `plan/`, `listing/` or `resolve/`, is refused, if a case of a down holds `source/`, or if `expected.json`, `ledger.json`, `command.json` or `statement.json` holds a field it does not know. A second test there takes each case of `plan/` that is an `up` with no `--to`, and each case of `listing/`, and fails unless the plan of an up is refused exactly when the listing holds a reason, with the reason that comes first in the order of the checks of a plan. The test in its `captures` folder checks the splitter against `captures/`. `crates/housemartin/tests/integration/folder.rs` also reads the `source/` of every case in `read/` and in `statements/` from its folder and expects the same result.
