# Context

The words this project uses, with one meaning each. Use them in code, tests and docs.

## What is migrated

**Migration** — one numbered change to a database's schema, written as SQL. _Avoid_: script, patch, changeset.
**Version** — the number that puts a migration in order. _Avoid_: id, revision.
**Name** — the part of a migration's file name between the version's underscore and `.sql`, for example `add_trades_table`. _Avoid_: title, slug.
**Text** (of a migration) — the migration file read as UTF-8, with a byte-order mark at the start dropped and every CRLF and lone CR made LF. The checksum covers the text.
**Source** — the full set of migrations and the settings given to the tool, from a folder or built into a binary (a built-in source). _Avoid_: migrations directory.
**Source folder** — the folder that a source is read from. _Avoid_: directory.
**Entry** (of a folder) — one thing that a folder holds directly: a file, a folder or something else, such as a symbolic link.
**Settings** — what a source declares about itself in its settings file, `housemartin.toml`: the format version, the numbering, the one-statement rule and the name of the ledger's database. _Avoid_: config.
**Numbering** — how a source numbers its versions: counter (1 to n with no gap, the default) or timestamp (gaps allowed).
**Target** — the ClickHouse server or cluster that the migrations are applied to. _Avoid_: instance, environment.
**Cluster** — servers that the configuration of a ClickHouse server lists under one name, in `system.clusters`. A command that is told the name keeps one ledger and one lock for all of them.
**Keeper** — the service that the servers of a cluster share to keep a replicated table the same on each and to pass on a statement that says `ON CLUSTER`: ClickHouse Keeper or ZooKeeper.
**Quorum** — the number of servers that must have a write before the server that took it answers. For a row of the ledger of a cluster it is every server of the cluster.
**Current database** — the database whose name the server returns from `currentDatabase()` at the start of a command. A table name without a database refers to a table there.
**Database binding** — the name of the current database recorded on the ledger table when it is created. Every command that uses this ledger must have the same current database.
**Address** (of a server) — the URL of the HTTP interface of a server, such as `http://localhost:8123`, as the command line takes it. It holds no user name and no password, and its query holds nothing but a database (`?database=<name>`).
**Parameter** (of an address) — one part of the query of an address, between two `&`, with a name and, after its first `=`, a value. The command line accepts only the parameter `database`. Not a request setting, which it would be if it were sent, and not a query parameter of a statement, such as `{t:Identifier}`.
**Checksum** — the SHA-256 of a migration's text, written as 64 lowercase hexadecimal characters. The ledger records it when the migration is applied. _Avoid_: fingerprint, digest.
**Statement** — one SQL statement inside the up or the down of a migration: the text of a piece, with the white space around it removed and everything inside it kept as written, comments included. The runner sends one statement in each request and the ledger records each one. A piece that holds only white space and comments is not a statement. _Avoid_: query, command.
**Piece** — one of the parts into which the top-level semicolons and the markers cut a text, before the white space around it is removed. A piece with no SQL in it is not a statement.
**Top level** — outside a string, a quoted name, a comment and a heredoc. Only a semicolon at the top level ends a statement.
**Token** — one unit of a migration's text that the splitter reads: white space, a comment, a string, a quoted name, a heredoc, a word, a number, a semicolon, one other character, or the pair `\G`.
**Significant token** — a token that is neither white space nor a comment.
**Word** — a token that starts with an ASCII letter, a `_`, or a `$` that opens no heredoc, and goes on with ASCII letters, digits, `_` and `$`. A keyword such as `INSERT` is a word in any ASCII letter case. A quoted name is not a word.
**Typographic string** — a string from `‘` to the first `’`. Nothing escapes inside it.
**Quoted name** — a name written in backticks or double quotes, or in the typographic double quotes `“` and `”`. _Avoid_: quoted identifier.
**Name** (in a statement) — a word or a quoted name. A number is not a name. Not the name of a migration (see Name).
**Heredoc** — text between two equal tags such as `$tag$` and `$tag$`, or `$$` and `$$`. A heredoc may hold a semicolon.
**Depth** — how many parentheses, square brackets and braces are open at a place in a statement.
**Data after FORMAT** — what an `INSERT` carries after `FORMAT` and its format name, read by the rules of that format. A migration cannot carry it, because a `;` in it is data.
**Data after VALUES** — what an `INSERT` carries from its word `VALUES` to the end of its statement. A server reads it by the type of each column, so the splitter never cuts after it: a statement that holds it must be the last statement of its section.
**Inside brackets** — said of a token in the data after VALUES: the depth is 1 or more where it starts.
**Between the rows** — said of a token in the data after VALUES: the depth is 0 where it starts. That includes before the first row and after the last one.
**Up** — the SQL in a migration that makes the change. Also the command that applies pending migrations. _Avoid_: upgrade.
**Down** — the SQL in a migration that undoes its up. Also the command that runs it. _Avoid_: downgrade, rollback.
**Irreversible** — marked by its author, with the marker `-- housemartin:irreversible`, as having no down.
**Marker** — the line `-- housemartin:down` or `-- housemartin:irreversible`: a line comment at the top level, alone on its line, that ends the up. A marker is never part of a statement. A comment that holds `housemartin:` and is not a marker is an error. _Avoid_: separator, delimiter.
**One-statement rule** — the setting `one_statement_per_migration`: when it is true, the up and the down each hold at most one statement.
**Section** — the up or the down part of a migration. A marker ends the up. _Avoid_: section for a folder that groups cases, such as `read/`, or for a part of a document; write folder or part.
**Session** — what a ClickHouse server keeps for one client from one request to the next, such as the current database, a setting changed with `SET` and a temporary table. The runner uses none: it sends each statement in a request of its own.
**Session statement** — a statement whose first words are `USE`, `SET` other than `SET DEFAULT ROLE`, or `CREATE TEMPORARY` or `CREATE OR REPLACE TEMPORARY`. These are its three forms. The format refuses it, because it acts on a session alone and the runner uses none.
**Text problem** — what makes the splitter refuse the text of a migration, at one line of it, such as a string that is never closed. Each text problem has an error kind of its own (see Error kind).

## What the tool records

**Ledger** — the table in the target where the tool records everything it did to the target: every attempt to apply or revert a migration, and each act on the target as a whole, such as clearing a lock. _Avoid_: bookkeeping table, history table, schema_migrations.
**Ledger revision** — the ledger table's nonzero UUID and the last sequence number checked together in a status or a history, or given by a run with the outcome row of its failed statement.
**Row** (of the ledger) — one event. A row is never changed and never deleted.
**Kind** — what a row records: `started`, `finished`, `refused`, `unknown` or `resolved` for a statement, `applied`, `reverted` or `adopted` for a migration, and `unlocked`, `disposable` or `protected` for the target.
**Closing row** — the `applied`, `reverted` or `adopted` row that the runner writes after the last statement of a migration of a plan. A plan of an adopt has no statement to send.
**Sequence number** — the whole number that puts the rows of the ledger in order: 1 for the first row, and 1 more for each row after it. _Avoid_: id, offset.
**Deduplication token** — the text that goes with the insert of a row of the ledger: the row's sequence number. The server stores the first insert for a token and drops a later one. Not a token of a migration's text (see Token).
**Outcome** — the row that follows the `started` row of a statement: `finished`, `refused` or `unknown`.
**Fit** (of a row) — a row fits its kind when the columns that the kind uses hold what the format allows.
**State** (of a ledger) — what its rows say when they are read in order, for each migration, and whether the target is disposable. No row stores it.
**State** (of a statement) — what its latest row in the attempt says: done, to send again or waiting for a person.
**State** (of a migration) — one of four in a listing: applied, partly reverted, partly applied or pending. There the four are exclusive: a partly reverted migration is not also listed as applied, and a partly applied one is not also listed as pending.
**Position** (of a statement) — the place of a statement in its section, counted from 1.
**Done** — said of a statement whose latest row in the attempt is `finished`, or `resolved` as ran.
**To send again** — said of a statement whose latest row in the attempt is `refused`, or `resolved` as not run.
**Waiting for a person** — the state of a statement that is unknown: its latest row in the attempt is `unknown`, or `started` with no row after it.
**Pending** — in the source, not yet applied to the target. Also said of a migration of a ledger that is not applied: its latest `applied`, `adopted` or `reverted` row is `reverted`, or it has none of the three.
**Applied** — said of a migration whose up finished, or that was adopted, and that was not reverted since. Its latest `applied`, `adopted` or `reverted` row in the ledger is `applied` or `adopted`.
**Reverted** — applied, then undone by its down, or passed by a rebuild when it is irreversible. The ledger keeps both events, and the migration is pending again. _Avoid_: rolled back, downgraded.
**Failed** — recorded in the ledger as started and not finished. A failed statement is either refused or unknown. _Avoid_: dirty.
**Refused** — failed, and proven not to have run. The next up sends the statement again.
**Refused list** — the list, in the format, of the failures that prove a statement never started.
**Unknown** — failed, with nothing to prove that the statement did not run: an error that is not on the refused list, a lost connection, or no outcome on record. A person must resolve it.
**Resolve** — a person's word on whether a statement ran, for a statement of an attempt or of the stored down of an applied migration. Also the command that records it.
**Resolution** — what a person says about a statement with `resolve`: that it ran, or that it did not run. _Avoid_: answer, which is what a server gives back.
**Attempt** — the rows of a migration's statements after its latest `applied`, `adopted` or `reverted` row. With none of the three, all the rows of its statements.
**Stopped partway** — said of a migration with a statement of its attempt done or waiting for a person. It is then partly applied or partly reverted.
**Stored down** — the statements of a down as an `applied` or `adopted` row holds them.
**Partly applied** — said of a pending migration with a statement of its attempt done or waiting for a person. The target may hold part of its up.
**Partly reverted** — said of an applied migration with a statement of its attempt done or waiting for a person. The target may hold part of its down.
**Ahead** — said of a target that holds applied migrations with no file in the source, each with a version above the highest version in the source. A pending migration never counts, not even one that stopped partway. In a listing the word is also said of one applied migration with no file whose version is above the highest version in the source, whatever the other migrations are, and with a source that holds no migration every applied migration counts as above.
**Adopt** — recording migrations as applied without running them, for a target that already holds their result. _Avoid_: stamp, baseline.
**Disposable** — said of a target whose data may be destroyed. Only a disposable target can be rebuilt.
**Protected** — said of a target that is not disposable, as every target is until a person marks it as disposable.
**Mark** — what the ledger of a target says of whether its data may be destroyed: disposable or protected. Also the command that sets it.
**Drift** — the source, the ledger and the target's real schema no longer agree. _Avoid_: mismatch.
**Rebuild** — reverting every applied migration of a disposable target with its stored down and applying every migration of the source again, in one run. An irreversible migration has no stored down: nothing is sent for it, and the ledger records it as reverted. It empties no database. Also the command that does it.
**Build** — the text that names the program that ran a command, recorded on each row of the ledger. Not the act of compiling a program.
**Label** — the text that a caller passes for one run, recorded on each row of the ledger.

## The parts of the tool

**Command line** — the commands that a person types, with their options, what each prints and its exit status. One implementation gives it to the standalone tool and to a program with a built-in source.
**Standalone tool** — the binary `housemartin` of the package `housemartin-cli`: the command line with the source read from a source folder.
**Plan** — the migrations that a command touches, in order, each with the statements to send and its closing row, worked out in full before anything runs.
**Prepared down** — a down whose plan a caller can review before confirming it. It may run only on the same database and ledger, at the same last sequence number, with the same plan.
**Listing** — every migration that the source holds, or that the state of a ledger shows as applied or as stopped partway, in ascending order of version, each with its name, its file, its state, each reason and whether it puts the target ahead. Making it never fails.
**Entry** (of a listing) — what a listing holds about one migration.
**Reason** (in a listing) — one problem that refuses an `up` of every pending migration because of one migration, with the error kind and the details that the error of the plan has.
**Core** — the part that holds the rules: reading the source, ordering, checksums, reading a ledger, planning, listing every migration and which statement a resolve may name. It does no input or output.
**Splitter** — the part of the core that cuts the text of a migration into its up and its down, and each into statements. It refuses a text it cannot cut with certainty, and a text that holds a session statement.
**Lexer** — the part of the splitter that reads the text one token at a time. A server has a lexer of its own, which the captures compare with it.
**Runner** — the part that carries out a plan against a target, records a resolve, clears a stale lock, sets the mark, takes a status or a history and makes a dry run. _Avoid_: executor, driver.
**Run** — one use of `up`, `down`, `adopt`, `rebuild`, `resolve`, `unlock` or `mark` on a target, from the check that the server answers to the release of the lock.
**Parse check** — the step of a run, and of a dry run, in which the server parses every statement of the plan and runs none of them.
**Dry run** — a look at what an `up`, a `down` or an `adopt` would do on a target, which changes nothing: the plan that the command would carry out, after the parse check of every statement of it, or the error that would end the command before its first statement. Not a run: it takes no lock and does not look at the lock, so the command itself can still be refused with `locked`.
**Confirmation** — a person's word that a command may go on and change a target. A person can answer `yes` on the terminal or use `--yes` for `down`, `adopt` and `mark disposable` and `--since` for `unlock`. _Avoid_: prompt.
**Hint** — what the command line writes after some errors, and in the text of a `status` under a lock that is held and under a statement that waits for a person: what to check, and each command to type. It is for people and is not part of the format. _Avoid_: tip, suggestion.
**Lock** — what stops two runners that share a ledger from applying migrations to one target at the same time: the table `lock` in the ledger's database, whose existence is the lock.
**Holder** (of the lock) — the run that holds the lock, as the comment of the lock's table names it by its database user, since when, its build and its label.
**Stale** (of a lock) — said of a lock whose run is no longer alive. Nothing on the target shows it: a person finds it out.
**Unlock** — clearing a stale lock by a person's word. Also the command that does it: it takes the lock over, writes one row `unlocked` and releases the lock.
**Status** — a look at a target that changes nothing: the name of the ledger's database in use, its revision when available, the holder of the lock if there is one, the state of the ledger, the plan of an up of every pending migration, or the error that refuses that plan, and the listing. Also the command that takes it. Not a run: it takes no lock.
**History** — a look at a target that changes nothing: every row of the ledger in sequence order, each with every column. Each `started` row also has its query id, and a mark when no outcome is directly after it. A history also holds the current database, the name of the ledger's database in use, its revision when available and the holder of the lock if there is one. Also the command that takes it. Not a run: it takes no lock.
**Takeover** — the step of an unlock that replaces the lock that was named with the lock of the unlock's own run, in one statement.
**Lost** (of a lock) — said of the lock of a run that is still alive, when the table `lock` is gone or its comment no longer holds the values that the run wrote.
**Text without its data** (of a statement) — the statement up to and including its first word `VALUES` that follows a word `INSERT`. The parse check sends it when a server refuses the whole statement.
**Query id** — the name under which a server runs a request, which the runner sets on each statement of a migration.
**Answer** — what a server gives back to a request: a success, or an error with its text.
**Error code** — a ClickHouse server's number for an error, at the start of its text. Not an error kind.

## Beyond Rust

**Format** — the written rules for migration files, for the ledger, for the plan, for a run and for the command line, with a version number. Every implementation follows it.
**Format version** — the number of the format a source is written for, set by `format` in the settings, and the number that a row of the ledger was written under. Not a migration's version.
**Conformance suite** — tests written as data, not as Rust, that every implementation must pass.
**Case** — one folder of the conformance suite: what an implementation is given, such as a source, a ledger or a command, and its expected result. _Avoid_: case alone for upper and lower case letters; write letter case.
**Error kind** — the stable name of an error in the format, such as `duplicate-version`. Every implementation reports the same kind. _Avoid_: error code, which is the server's number.
**Probe** — one SQL text in `conformance/captures/` that is sent to a real server and checked against the splitter. A probe may name request settings.
**Request setting** — a ClickHouse setting sent in the URL of the request that carries SQL, such as `async_insert=1`. It overrides the user's profile, and the `SETTINGS` clause of a statement overrides it. Not the source's settings, which are in `housemartin.toml`. _Avoid_: query setting, option.
**Capture** — the answer a real server gave to a probe, kept as data with the server's version and the date. _Avoid_: recording, fixture.
**Sweep** — the one request in `conformance/captures/` that asks the server how it reads every control character and every code point above ASCII, each in turn.
**Port** — an implementation of the tool for another language. _Avoid_: binding, when a rewrite is meant.
