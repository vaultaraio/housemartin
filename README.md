# housemartin

Schema migrations for ClickHouse, written in Rust: a library, a command-line tool, and a written format that other languages can implement.

> **Status: early development.** It works on one server and on a named cluster, from the command line and from a Rust program. Nothing is released: each 0.0.0 release on crates.io is a placeholder that holds a name.

## What it does

- **Migrations as numbered SQL files.** Each file holds its up and its down, or says plainly that it cannot be undone.
- **A ledger that records every statement.** ClickHouse schema changes are not transactional, so a migration can stop partway. housemartin records each statement, so it can say exactly where a run stopped and continue from there.
- **Checksums.** An applied migration whose file was edited is refused, and so is one whose file is gone while the source holds a later one.
- **Strict order.** A gap in the versions is refused, unless the source uses timestamp numbering. With either numbering, `up` and `up --to` refuse a pending migration if a higher version is applied or partly applied.
- **A lock.** Two runs that share a ledger cannot migrate one target at the same time.
- **Errors at compile time** when a Rust program builds its migrations in.
- **One command set**, as a standalone tool and inside your own program: `new`, `check`, `status`, `history`, `up`, `down`, `adopt`, `rebuild`, `resolve`, `unlock` and `mark`.

Not built yet: a ledger inside a database of the engine `Replicated`; a drift check of the real schema against the migrations; and a check of the migrations against ClickHouse's best-practice rules.

It is not a ClickHouse client, a query builder or a tool for moving data. It has no template language: the SQL in a migration is the SQL that runs.

## First use

The command line has eleven commands so far: `new` writes the next migration file and `check` says whether the source is sound, and neither needs a server; `status` reads a server and shows what is applied, what is pending and who holds the lock; `history` shows every row of the ledger in order; `up` applies the pending migrations and `down` reverts applied ones; `adopt` records migrations as applied without running them; `rebuild` reverts and applies every migration again on a disposable target; `resolve` records on a server whether a failed statement ran; `unlock` clears the lock that a dead run left; and `mark` marks a target as disposable or protected. Build the tool from this repository with `cargo build -p housemartin-cli`, which makes `target/debug/housemartin`, or run it with cargo:

```sh
cargo run -p housemartin-cli -- --source crates/housemartin/migrations check
```

In a project of your own:

```text
$ housemartin new "Create trades"
migrations/0001_create_trades.sql
$ housemartin check
error (empty-up): migration file `0001_create_trades.sql` has no statement before the marker on line 3; write the statements of the up before it
```

The new file says where to write the up and the down. Write them, for example:

```sql
CREATE DATABASE market;
CREATE TABLE market.trades (id UInt64) ENGINE = MergeTree ORDER BY id;
-- housemartin:down
DROP DATABASE market;
```

```text
$ housemartin check
the source is sound: 1 migration
```

`--source <folder>` names the source folder, and without it the folder is `migrations` in the folder that the tool runs in. `new` needs a sound source: write the migration that `new` made before you call `new` again, or the second call is refused with the error of the first file.

`status` shows what a target holds. It only reads. With the one migration that was written above, on a server with no ledger yet:

```text
$ housemartin status --url http://localhost:8123
server: http://localhost:8123
ledger database: housemartin
ledger revision: unavailable
lock: none
migrations:
  1  create_trades  pending
an up would apply 1 migration
```

The text is for people and may change. With `--json` it prints one JSON object with every fact of the text, for programs:

```text
$ housemartin status --url http://localhost:8123 --json
{"server":{"url":"http://localhost:8123","database":null,"cluster":null},"ledger_database":"housemartin","revision":null,"lock":null,"disposable":false,"migrations":[{"version":1,"name":"create_trades","file":"0001_create_trades.sql","state":"pending","reasons":[],"ahead":false}],"up":{"outcome":"apply","count":1}}
```

The exit status is 0 whenever the status was read, also when an `up` would be refused.

`up` applies every pending migration, and `up --to <version>` stops at that version. With `--dry-run` it prints each statement that it would send and changes nothing, after the server has parsed all of them:

```text
$ housemartin up --dry-run --url http://localhost:8123
server: http://localhost:8123
would apply 1 create_trades
  statement 1:
    CREATE DATABASE market
  statement 2:
    CREATE TABLE market.trades (id UInt64) ENGINE = MergeTree ORDER BY id
would apply 1 migration; nothing was changed
$ housemartin up --url http://localhost:8123
server: http://localhost:8123
applied 1 create_trades
applied 1 migration
```

There is no step before the first `up`: it creates the ledger.

`down <count>` reverts that many migrations, and `down --to <version>` reverts every one above that version, `down --to 0` all of them. It first prints what it would send, the statements of each down as the ledger holds it, and then asks, unless the target is [marked disposable](#a-target-that-may-be-destroyed). Only the answer `yes` goes on:

```text
$ housemartin down 1 --url http://localhost:8123
server: http://localhost:8123
would revert 1 create_trades
  statement 1:
    DROP DATABASE market
would revert 1 migration
This will revert 1 migration on the server at http://localhost:8123. Type yes to go on, or anything else to stop: yes
reverted 1 create_trades
reverted 1 migration
```

Both `yes` and `--yes` confirm only the plan that `down` just printed. If another run changes the ledger before `down` takes the lock, the command stops with `down-changed`. Review the new plan before confirming again.

A script has no one to answer, so it gives `--yes`, which goes on with no question. Without `--yes`, when standard input is not a terminal, `down` on a protected target prints its plan and is refused:

```text
error (confirmation-needed): the command asks before it changes the target, and standard input is not a terminal, so no one can answer and nothing was changed; run the command from a terminal, or give `--yes` to go on with no question
```

`down --dry-run` prints the plan and asks nothing. `up`, `down`, `adopt` and `rebuild` take `--label <text>`, which the ledger records on every row of the run. When the result of a run cannot be printed, the command ends with `output-not-written` although the run may have been carried out: read a `status` to find out.

### A target that may be destroyed

Every target is protected until a person marks it as disposable. Mark a development or test target as disposable: its data may then be destroyed, `down` reverts with no question, and `rebuild` is allowed. `mark disposable` asks first, and `--yes` skips that question. `mark protected` protects the target again.

```text
$ housemartin mark disposable --url http://localhost:8123
server: http://localhost:8123
This will mark the target as disposable (its data may then be destroyed: `down` reverts with no question, and `rebuild` is allowed) on the server at http://localhost:8123. Type yes to go on, or anything else to stop: yes
marked the target as disposable: `down` reverts with no question, and `rebuild` is allowed
```

`rebuild`, or `runner.rebuild().await?` in a program, reverts every applied migration and applies every migration again, in one run. It is refused on a protected target. A file that was edited since it was applied is applied as it is now. An irreversible migration does not refuse it: nothing is sent for that migration, and what it did to a table goes when the down of the migration that made the table drops it. It removes only what the downs remove: a table made by hand, or what a migration that stopped partway left, stays. When an irreversible migration itself created something that no other down removes, the `up` that follows fails on the statement that creates it again, unless that statement says `IF NOT EXISTS`, and the error names the statement. It also fails when an irreversible migration removed something that an older down drops: that down fails, and the error names the statement. To avoid that, write the down of a table or a column that a later irreversible migration removes with `IF EXISTS`, so that a rebuild can pass it. When nothing at all should be left, drop the target's databases and the ledger's database by hand and run `up`.

```text
$ housemartin rebuild --url http://localhost:8123
server: http://localhost:8123
reverted 1 create_trades
reverted 1 migration
applied 1 create_trades
applied 1 migration
```

### Telling it the server

A command that needs a server is told it in the same way in the tool and in a program with a built-in source. A flag wins over its variable:

| Option | Variable | When neither is given |
| --- | --- | --- |
| `--url <address>` | `HOUSEMARTIN_URL` | `http://localhost:8123` |
| `--user <name>` | `HOUSEMARTIN_USER` | no user is named, and the server takes the user `default` |
| `--database <name>` | `HOUSEMARTIN_DATABASE` | no database is named, and the server takes the one that the address names with `?database=`, else the default database of the user |
| `--cluster <name>` | `HOUSEMARTIN_CLUSTER` | no cluster is named, which is right for one server. See [Clusters](#clusters) |

What the server takes when nothing is named was checked with ClickHouse 27.1.1.785 on 23 December 2026.

The password is never a flag, so that it stays out of the history of a shell. It is the variable `HOUSEMARTIN_PASSWORD`, or with `--ask-password` the answer to a question on the terminal, which does not show what is typed. An address that holds a user name or a password is refused. An address whose query holds anything but a database is refused too, because the command line sends no other part of a query to the server.

## A database that already exists

For a database that already holds your tables, write the migration files that describe them, then `adopt` them. `adopt --to <version>` records the migrations up to that version as applied and runs none of them, so the next `up` sends only what comes after. It takes your word that the database holds their result, and asks as `down` does, on a disposable target too; `--yes` skips the question and `--dry-run` changes nothing. If you ran `up` first and it stopped partway, resolve each statement that it sent of that migration as not run, then adopt. See [an adopt made by mistake](docs/recovery.md#an-adopt-made-by-mistake).

```text
$ housemartin adopt --to 1 --url http://localhost:8123
server: http://localhost:8123
would adopt 1 create_trades
would adopt 1 migration
an adopt records each migration above as applied and runs none of them; nothing checks that the target already holds their result
This will adopt 1 migration on the server at http://localhost:8123. Type yes to go on, or anything else to stop: yes
adopted 1 create_trades
adopted 1 migration
```

## Inside a Rust program

A Rust program depends on the `housemartin` crate of this repository. The library re-exports the official [`clickhouse`](https://crates.io/crates/clickhouse) client as `housemartin::clickhouse`, so a program builds its client from the version that the library uses and needs a line for `clickhouse` in its own manifest only to turn on a feature of the client, such as TLS. The program below is whole, with Tokio as its async runtime (the features `macros` and `rt-multi-thread` of `tokio`, checked with version 1.55.0 on 23 December 2026): it makes a client, names the folder of its migrations and calls `up`.

```rust
use std::process::ExitCode;

use housemartin::UpCommand;
use housemartin::clickhouse::Client;

#[tokio::main]
async fn main() -> ExitCode {
    if let Err(error) = migrate().await {
        eprintln!("{error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

async fn migrate() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::default().with_url("http://localhost:8123");
    let source = housemartin::read_folder("migrations")?;

    let plan = housemartin::runner!(client, source)
        .up(UpCommand::All)
        .await?;

    for migration in plan.migrations() {
        println!("applied {}", migration.name());
    }
    Ok(())
}
```

Its `main` prints the error's message and ends with a failure status, because a program that returns an error from `main` prints its debug form, and the message is the part that says what to do. (Checked with Rust 1.99.1 on 23 December 2026, in the source of its standard library.) `read_folder` returns a `FolderError` and `up` a `RunError`: call `kind()` on either, before `?` puts it in the `Box`, for the error's stable name, such as `locked`.

`source!` puts the migrations into the program itself: it reads the folder when the program is compiled, so the folder does not have to travel with the program, and an error of the source stops the compile. Two things change. The line that reads the folder becomes this one, with no `?`, because the expression is a `Source` and not a `Result`:

```rust
let source = housemartin::source!("migrations");
```

A new migration is a file that is added, and Cargo does not by itself compile a program again for an added file. So the package also gets the file `build.rs`, beside its manifest:

```rust
fn main() {
    println!("cargo::rerun-if-changed=migrations");
}
```

Without it, Cargo compiles the program again after the text of a file changes and after a file is removed, and not after a file is added, in the folder or in a new subfolder of it. With it, Cargo compiles the program again after each of the four. (Checked by compiling a program with Cargo 1.99.1 on 23 December 2026.)

`source!` takes a relative path from the folder of the package's manifest, and `read_folder` takes one from the folder that the program runs in. Stay with `read_folder` when the folder is chosen when the program runs.

The folder `migrations` holds the file `0001_create_trades.sql` of the first use above.

The first run creates the ledger, so there is no step before it. `down` takes a `DownCommand`, such as `DownCommand::To(0)` to revert every applied migration. The client has no TLS by default (read in the manifest of `clickhouse` 0.15.3 on 22 December 2026): a program that needs it adds `clickhouse` to its own manifest, in the version that the library uses (0.15 today), with a TLS feature, and Cargo then builds one copy of the client with that feature on (checked with Cargo 1.99.1 on 22 December 2026). The feature `cli` of `housemartin`, which gives a program its command line, brings TLS with the root certificates of the system.

A program with a built-in source gets the commands from one line. It turns on the feature `cli` of `housemartin` in its manifest, and its `main` is this:

```rust
fn main() -> std::process::ExitCode {
    housemartin::command_line!(housemartin::source!("migrations"))
}
```

Such a program has `check`, `status`, `history`, `up`, `down`, `adopt`, `rebuild`, `resolve`, `unlock` and `mark`, and no `--source` and no `new`, because its source is inside it.

To look at a target before you act, call `status`. It shows who holds the lock and lists every migration with its state (applied, pending or stopped partway) and with each reason that an `up` would be refused because of it. It only reads, and a lock that is held does not refuse it. Here `runner` is what `housemartin::runner!(client, source)` makes:

```rust
let status = runner.status().await?;

println!("ledger database: {}", status.ledger_database());
if let Some(holder) = status.lock_holder() {
    println!(
        "locked by user {} since {} UTC, build {}, label {}",
        holder.user, holder.since, holder.build, holder.label
    );
}
for migration in status.listing().migrations() {
    println!(
        "{} {} {}",
        migration.version().get(),
        migration.name(),
        migration.state().name()
    );
    for reason in migration.reasons() {
        println!("  an up would be refused: {reason}");
    }
}
```

To see what an `up` or a `down` would send before anything changes, call `dry_run_up` or `dry_run_down` with the same command. Each returns the plan, after the server has parsed every statement of it, and changes nothing; neither looks at the lock, so the command itself can still be refused with `locked`. For a database that already holds your tables, `adopt(version)` records the migrations up to that version as applied without running them, and `dry_run_adopt(version)` shows what it would record.

When a person will confirm a down, call `let prepared = runner.prepare_down(command).await?`, show the migrations and statements in `prepared.plan()`, and call `prepared.execute().await?` only after confirmation. The runner holds no lock while the person decides. Under the lock it checks the current database, the ledger table and its last sequence number, and the full plan. If any changed, `down-changed` means this run reverted nothing. Prepare the down again and ask for fresh confirmation. A direct `runner.down(command)` runs without confirmation.

**Keep the same current database for every command that shares a ledger.** A new ledger records the name the server selected, including a user's default. The runner keeps it for the command. If you get `database-differs`, check the server and ledger, then select the original database with `client.with_database("default")` or `--database default`, replacing `default` with the recorded name. Giving the same data a fresh ledger can apply migrations twice. SQL can still name other databases, as in `market.trades` above. If you get `ledger-not-bound`, see [a ledger with no binding](docs/recovery.md#a-ledger-with-no-binding).

Tests that run side by side on one server each need a ledger of their own, because one ledger has one lock. `with_ledger_database` gives a runner the name of its ledger's database, in place of the one that the source's settings name. In the example each test also has a database of its own for its tables, and the migrations name their tables without a database, so that a table is made in the database of the test's client (checked with ClickHouse 27.1.1.785 and version 0.15.3 of `clickhouse` on 23 December 2026). The sample migration above is different: it names the database `market`, so with that file two tests would work on the same tables.

```rust
use housemartin::UpCommand;
use housemartin::clickhouse::Client;

/// Gives one test a database and a ledger of its own, and applies the migrations there.
async fn migrated(test: &str) -> Result<Client, Box<dyn std::error::Error>> {
    let server = Client::default().with_url("http://localhost:8123");
    server
        .query(&format!("CREATE DATABASE IF NOT EXISTS {test}"))
        .execute()
        .await?;
    // A migration that names its tables without a database makes them in this one.
    let client = server.with_database(test);
    let source = housemartin::read_folder("migrations")?;
    housemartin::runner!(client.clone(), source)
        .with_ledger_database(format!("{test}_ledger"))?
        .up(UpCommand::All)
        .await?;
    Ok(client)
}

#[tokio::test]
async fn a_trade_is_stored() {
    let client = migrated("a_trade_is_stored")
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    // The test works on its own tables through `client`.
}

#[tokio::test]
async fn a_quote_is_stored() {
    let client = migrated("a_quote_is_stored")
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    // The test works on its own tables through `client`.
}
```

The name follows the rule of the setting `ledger_database`: the letters `A` to `Z` and `a` to `z`, digits and underscores, not empty, and no digit first. A ledger of its own is a lock of its own: two runs with different ledger databases are not kept apart, so give one only to runs that work on different data.

The example leaves the two databases of each test on the server. So on the next run the `up` has nothing to do, and the tables still hold the rows of the run before. A test that must start empty drops its two databases first, or takes new names.

## Clusters

Name the cluster once, with `--cluster <NAME>`, with the variable `HOUSEMARTIN_CLUSTER` (the flag wins) or with `Runner::with_cluster` in a program. An empty name names no cluster. The name is the one under which the configuration of the servers lists the cluster:

```sh
housemartin up --url http://localhost:8123 --cluster main
```

housemartin then keeps one ledger and one lock for the whole cluster. Each server needs the cluster in its configuration and a keeper, and no macro. A command with no cluster named is refused on a server that has a keeper and is part of a cluster with other servers, with `cluster-not-named`, and where the ledger was made with a name, with `cluster-differs`.

- **Your migrations are sent as they are written.** A statement that must run on every server says `ON CLUSTER` itself, so one source serves a laptop and a cluster only if its statements fit both.
- **Every server must be alive.** `up`, `down`, `adopt`, `rebuild`, `resolve`, `unlock` and `mark` check it first, and are refused with `cluster-not-whole` when a server does not answer. `status`, `history` and a dry run make no such check. A run waits without limit for a statement that says `ON CLUSTER`, the release of its own lock included: a run that lost a server after its first check does not end until the server is back or a person stops it.
- **After you add a server to the cluster, run `up` once.** It gives the new server the ledger's database and its copy of the ledger, also when nothing is pending or when it is refused because a statement waits for a person. Until then, a `status` or a dry run through the new server shows every migration as pending and a `history` shows no row, a `resolve` records nothing and ends with the server's code 285, and an `unlock` ends with code 81 and leaves its own lock on the other servers (ClickHouse 27.1.1.785, 31 December 2026, measured with the tool on a server from which the ledger's database had been dropped, which stands for a new server).
- **Write `SYNC` on a drop of a replicated table that you make again.** A plain drop keeps the table for up to 480 s, and a create at the same path then fails with code 253 (ClickHouse 27.1.1.785, 31 December 2026). housemartin sends a drop as it is written, so that `UNDROP` stays possible: a dropped table came back with `UNDROP TABLE` (same version and date).
- **Rights.** The rights that an account needs on a cluster were not measured. It needs the right to create the ledger's database, because `up`, `down`, `adopt`, `rebuild`, `resolve` and `mark` send that statement to every server each time. An account that cannot read `system.clusters`, or does not see `system.zookeeper` in `system.tables`, is never refused with `cluster-not-named`, so on a cluster grant it `SELECT` on both (ClickHouse 27.1.1.785, 31 December 2026, measured on one server, which has no `system.zookeeper`: the grant on that table was not tried).

Left out: ClickHouse Cloud (not tested), a ledger inside a database of the engine `Replicated`, a run while a server is down and a cluster with no keeper. A ledger that was made on one server is not turned into the ledger of a cluster: with a cluster named, it is refused with `cluster-differs` and nothing is changed. To go on, drop or rename that ledger's database on that server, then run `adopt --cluster <NAME> --to <VERSION>`. The old rows are not carried over (tried with the tool on ClickHouse 27.1.1.785 on 1 January 2027: after a rename and the adopt through one server, a `status` through another listed the migrations as applied). [docs/recovery.md](docs/recovery.md#a-statement-that-the-server-answered-with-an-error) says what to know about a `resolve` after a server was added.

## When something fails

A migration can stop partway, and housemartin does not guess what happened. `status` shows where a run stopped, and `history` shows every attempt as it was recorded. Both only read. [docs/recovery.md](docs/recovery.md) has the steps for each case below, and for the ones that are rarer.

### A statement fails

When the server answers a statement with an error and the ledger revision is available, `up`, `down` and `rebuild` give the two `resolve` commands under the error. Here statement 2 of migration 2 misspells the table `trades` as `tradez` (ClickHouse 27.1.1.785, 31 December 2026):

```text
$ housemartin up --url http://localhost:8123
error (statement-failed): statement 2 of the up of migration 2 (`add_venue`) failed: Code: 60. DB::Exception: Could not find table: tradez. (UNKNOWN_TABLE) (version 27.1.1.785 (official build))
Its query id is `housemartin-8`. No `up` or `down` runs until `resolve` records whether it ran: version 2, section up, position 2
hint: if the statement could have changed something before it failed, or left work running, check the target first. Then record whether it ran:
  housemartin resolve --migration 2 --section up --statement 2 --at 182df07e-0354-4681-a7e4-50c643fff7df:9 --url http://localhost:8123 --not-run
  housemartin resolve --migration 2 --section up --statement 2 --at 182df07e-0354-4681-a7e4-50c643fff7df:9 --url http://localhost:8123 --ran
```

The misspelled table changed nothing, so paste the `--not-run` line, correct the statement in its file and run `up` again. Use `--ran` only after confirming the effect on the target.

When no answer came from the server, the statement may still be running, and the hint leads to `status` instead. Make sure that the run and its query have stopped before you record anything.

### A run was killed

A killed run leaves its lock, and a lock never expires. The next run is refused with `locked`, and `status` shows who holds the lock. Make sure first that the run and its queries have stopped: clearing the lock of a live run stops that run, and a statement that it has sent goes on. Then `housemartin unlock` shows the lock and asks for `yes`. A script gives `--since "<time>"`, with the time that a person saw, and is asked nothing. There is no `--yes`. Use `--label <text>` to label the row.

### A down stops partway

**Do not repeat a count after an interrupted down.** Suppose versions 1, 2 and 3 are applied. If `down 2` reverts version 3 and stops before starting version 2, another `down 2` could also revert version 1. The error names the version that the down was to keep: preview `down --to <version> --dry-run` and compare it with the first plan. [The steps](docs/recovery.md#a-down-that-stopped-partway) say what to check first.

### An unfinished migration file

When an unfinished migration file stops a command with `empty-up`, finish the file or move it out of the folder.

## Known limits

- **Name the cluster.** Without a name the ledger and the lock are tables of one server, and on a cluster each server would get its own. [Clusters](#clusters) says who is not told this and what is left out.
- **One build of ClickHouse is tested.** The checks of this project run against ClickHouse 27.1.1.785, a build of its main branch. No other version is covered by a check yet.
- **The account must get whole results.** housemartin plans from the rows that the server returns. An account whose settings cut a result short with no error makes it plan from a shorter ledger. With `limit = 3` in the settings of the database user and a ledger of 18 rows in one part, `status` showed an applied migration as stopped partway, with no error. With `max_result_rows` and the overflow mode `throw`, the same read failed with code 396 and nothing was shown (both measured by hand on ClickHouse 27.1.1.785, 31 December 2026). Give the tool an account whose settings do not cut a result, or that throws when a limit is reached.
- **Use a ClickHouse profile that permits `use_query_cache=0`.** The runner [bypasses the query cache](docs/adr/0074-the-runner-bypasses-the-query-cache.md) to avoid repeating migrations. In a test of the standalone tool on 30 December 2026, ClickHouse 27.1.1.785 with `use_query_cache=1 READONLY` rejected the first `SELECT currentDatabase()` with code 452. The tool reported `server-not-answering` and changed nothing.
- **A database that is dropped and made again under the same name is not told apart.** The database binding of a ledger checks a name.
- **A lock never expires.** A person clears the lock of a dead run, as [above](#a-run-was-killed).
- **No test covers a run over HTTPS that succeeds.** [TLS](#tls) says what was checked by hand.
- **No check of this project runs on Windows.**

## Reference

### Exit status and errors

The status is 0 when the command did what was asked, 1 when it was refused or failed and 2 when it was typed wrong. An error goes to standard error as `error (<kind>): <message>`, where the kind is a stable name that a script can read. What was typed wrong gets the parser's own message there.

`mark disposable` and `mark protected` take `--yes`, `--label <text>` and the options that name the server; [the format](docs/format.md#mark) says which row they write. `rebuild` takes `--label <text>` and the same options; [the format](docs/format.md#the-plans-of-a-rebuild) says what it does and when it is refused.

### Read the recorded attempts

`history` shows every row of the ledger in order, with the server's time in UTC, the database user, the build and the label. It only reads, and it works while the lock is held. The first command prints text, and the second prints one JSON object:

```text
$ housemartin history --url http://localhost:8123
$ housemartin history --url http://localhost:8123 --json
```

Both forms leave out statement text, stored downs and messages, and `--details` adds them. Keep that output private, because a statement and a message of the server can hold secrets. `runner.history().await?` returns the same rows to a Rust program, with everything that `--details` shows.

Each `started` row carries the query id of that attempt, made of the name of the ledger's database and the sequence number of the row, such as `housemartin-41`. With that id you find the attempt on the server. A start with no outcome row directly after it is marked `no recorded outcome` in the text and `"missing_outcome":true` in the JSON. The mark says nothing about whether the statement took effect.

### TLS

An address starts with `http://` or `https://`. An `https://` address is spoken to over TLS with the root certificates of the system, and there is nothing more to set. The variables `SSL_CERT_FILE` and `SSL_CERT_DIR` name certificates to use in place of the system's (checked in the source of `rustls-native-certs` 0.8.5 on 23 December 2026). When the system gives no certificate that can be used, the command ends with `no-root-certificates`. An `http://` address needs no certificate.

No test covers a run over HTTPS that succeeds, because the test server has no certificate. A test shows that an `https://` address is spoken to over TLS, by the error of a server that speaks plain HTTP. One `status` over HTTPS that succeeded was made by hand on 23 December 2026, on macOS 27.2.1 with ClickHouse 27.1.1.785, `clickhouse` 0.15.3 and `rustls` 0.23.49: the certificate of the server was signed by a throwaway authority, and `SSL_CERT_FILE` named the certificate of that authority. Without `SSL_CERT_FILE` the same command was refused with `invalid peer certificate: UnknownIssuer`.

A program that turns `cli` on gets the client with TLS also for its own code. `Client::default()` of `clickhouse` 0.15.3 then panics on a machine with no root certificate that can be used, also for an `http://` address (checked on 23 December 2026). The command line itself never does.

### The names of the crates

The project's crates are on crates.io as `housemartin`, `housemartin-core`, `housemartin-macros` and `housemartin-cli`. Each is at version 0.0.0 there, a placeholder with no functionality. The install steps go here when the first version is released.

Two names are worth knowing now, because they differ:

- The command you type is `housemartin`, for example `housemartin check`.
- The package that installs that command is `housemartin-cli`. You name it once, in `cargo install housemartin-cli`. The package `housemartin` is the library that Rust programs depend on.

## Working on it

You need four things: Rust from [rustup](https://rustup.rs), which installs the version that `rust-toolchain.toml` names, the C compiler that it needs to link, [just](https://github.com/casey/just) and [pre-commit](https://pre-commit.com). The build uses the C compiler too, because the TLS library of the command line compiles C code.

```sh
just setup    # install the git hooks, once after you clone
just check    # run the checks to pass before you open a pull request
just          # list the other recipes
```

CI runs `just ci` on every pull request. That adds a secret scan of the history, a dependency audit, mutation tests, a check of line coverage and the tests that need a real ClickHouse server. CI installs the tools for those and starts a server and a cluster, so you do not have to. To run `just ci` yourself you need the tools, a server and the cluster that `just cluster-start` starts.

| Path | Holds |
| --- | --- |
| `crates/housemartin` | The library that programs depend on |
| `crates/housemartin-core` | The rules, with no input or output |
| `crates/housemartin-macros` | Compile-time support for building migrations into a binary |
| `crates/housemartin-cli` | The standalone `housemartin` binary |
| `docs/adr/` | One short record for each design decision |
| `docs/recovery.md` | The steps after a run that stopped partway |
| `docs/format.md` | The format of a source, of the ledger, of a plan, of a run and of the command line, which every implementation follows |
| `conformance/` | Test cases written as data, for every implementation |
| `CONTEXT.md` | The words the project uses, with one meaning each |
| `justfile` | The everyday commands |

`housemartin-core` reads a source and its settings, and gives each migration its checksum, the statements of its up and either the statements of its down or the mark that it is irreversible. It also reads the rows of a ledger, given to it as data, and works out the state of each statement and migration and whether the target is disposable. From a source, that state and a command, it makes the plan of an up, of a down or of an adopt, or the two plans of a rebuild: the statements to send, in order, and the row that closes each migration, or one error. It also lists every migration with its state. It also says whether a person may resolve a statement of a ledger. `housemartin` reads the files of a source from a folder, or has the macro of `housemartin-macros` put them into a binary, and carries such a plan out on one server or a named cluster: it creates the ledger, holds a lock, has the server parse every statement first, and records each statement as it sends it. It also records a person's resolve of a statement, clears a stale lock, marks a target as disposable or protected, reads the status and history of a target and makes a dry run of an `up`, of a `down` or of an adopt. `housemartin-cli` is the standalone tool: the command line with `check`, `new`, `status`, `history`, `up`, `down`, `adopt`, `rebuild`, `resolve`, `unlock` and `mark`.

## Design

The reasons behind the design are in [docs/adr/](docs/adr/). The format of a source, of the ledger, of a plan, of a run and of the command line is in [docs/format.md](docs/format.md), a draft that may change until the first release. The words the project uses are defined in [CONTEXT.md](CONTEXT.md).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). To report a security problem, see [SECURITY.md](SECURITY.md).

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.

## Trademark

ClickHouse is a trademark of ClickHouse, Inc. housemartin is an independent project. It is not affiliated with or endorsed by ClickHouse, Inc.
