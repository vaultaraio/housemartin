# housemartin

Schema migrations for ClickHouse, written in Rust: a library, a command-line tool, and a written format that other languages can implement.

> **Status: early development.** What works now, with the code of this repository: building the migrations of a folder into a Rust program or reading them from the folder, an `up`, a `down`, a `resolve` of a statement, an `unlock` of a stale lock, the status and history of a target and a dry run of an `up` or of a `down` on one server, called from Rust, and a command line with `check`, `new`, `status`, `history`, `up`, `down`, `resolve` and `unlock`. What does not work yet: clusters. Nothing is released: each 0.0.0 release on crates.io is a placeholder that holds a name.

## What it is being built to do

- **Migrations as numbered SQL files.** Each file holds its up and its down, or says plainly that it cannot be undone.
- **A ledger that records every statement.** ClickHouse schema changes are not transactional, so a migration can stop partway. housemartin records each statement, so it can say exactly where a run stopped and continue from there.
- **Checksums.** An applied migration whose file was edited is refused, and so is one whose file is gone while the source holds a later one.
- **Strict order.** A gap in the versions is refused, unless the source uses timestamp numbering. With either numbering, `up` and `up --to` refuse a pending migration if a higher version is applied or partly applied.
- **A lock.** Two runs that share a ledger cannot migrate one target at the same time.
- **Single servers and clusters.** Both the Replicated database engine and `ON CLUSTER`.
- **Errors at compile time** when a Rust program builds its migrations in.
- **One command set**, as a standalone tool and inside your own program: `new`, `up`, `down`, `status`, `history`, `check` and more.
- **Checks before you run.** A drift check of the real schema against the migrations, and a check of the migrations against ClickHouse's best-practice rules.

It is not a ClickHouse client, a query builder or a tool for moving data. It has no template language: the SQL in a migration is the SQL that runs.

## Using it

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

One migration of that folder, `migrations/0001_create_trades.sql`:

```sql
CREATE DATABASE market;
CREATE TABLE market.trades (id UInt64) ENGINE = MergeTree ORDER BY id;
-- housemartin:down
DROP DATABASE market;
```

The first run creates the ledger, so there is no step before it. `down` takes a `DownCommand`, such as `DownCommand::To(0)` to revert every applied migration. The client has no TLS by default (read in the manifest of `clickhouse` 0.15.3 on 22 December 2026): a program that needs it adds `clickhouse` to its own manifest, in the version that the library uses (0.15 today), with a TLS feature, and Cargo then builds one copy of the client with that feature on (checked with Cargo 1.99.1 on 22 December 2026). The feature `cli` of `housemartin`, which gives a program its command line, brings TLS with the root certificates of the system.

**Keep the same current database for every command that shares a ledger.** A new ledger records the name the server selected, including a user's default. The runner keeps it for the command. If you get `database-differs`, check the server and ledger, then select the original database with `client.with_database("default")` or `--database default`, replacing `default` with the recorded name. Giving the same data a fresh ledger can apply migrations twice. SQL can still name other databases, as in `market.trades` above. If you get `ledger-not-bound`, see [Recovering an older ledger](#recovering-an-older-ledger).

**Use a ClickHouse profile that permits `use_query_cache=0`.** The runner [bypasses the query cache](docs/adr/0074-the-runner-bypasses-the-query-cache.md) to avoid repeating migrations. In a test of the standalone tool on 30 December 2026, ClickHouse 27.1.1.785 with `use_query_cache=1 READONLY` rejected the first `SELECT currentDatabase()` with code 452. The tool reported `server-not-answering` and changed nothing.

To look at a target before you act, call `status`. It shows who holds the lock and lists every migration with its state (applied, pending or stopped partway) and with each reason that an `up` would be refused because of it. It only reads, and a lock that is held does not refuse it. Here `runner` is what `housemartin::runner!(client, source)` makes:

```rust
let status = runner.status().await?;

println!("ledger database: {}", status.ledger_database());
if status.is_guarded() {
    println!("A lock release or takeover may be in progress.");
}
if let Some(holder) = status.lock_holder() {
    println!(
        "locked by user {} since {} UTC, build {}, label {}, lock ID {}",
        holder.user, holder.since, holder.build, holder.label, holder.id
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

To see what an `up` or a `down` would send before anything changes, call `dry_run_up` or `dry_run_down` with the same command. Each returns the plan, after the server has parsed every statement of it, and changes nothing; neither looks at the lock, so the command itself can still be refused with `locked`.

When a person will confirm a down, call `let prepared = runner.prepare_down(command).await?`, show the migrations and statements in `prepared.plan()`, and call `prepared.execute().await?` only after confirmation. The runner holds no lock while the person decides. Under the lock it checks the current database, the ledger table and its last sequence number, and the full plan. If any changed, `down-changed` means this run reverted nothing. Prepare the down again and ask for fresh confirmation. A direct `runner.down(command)` runs without confirmation.

After a down accepts its plan under the lock, `Runner::down` and `PreparedDown::execute` report a failure as `RunError::DownInterrupted`. Match its boxed `error` for the original cause. `kind()` still gives that cause’s kind. `reverted` lists the versions whose closing rows this run confirmed, `planned` counts the original migrations, and `version_to_keep` is the highest applied version the plan would leave, or 0 for none. A lost reply can hide a successful write or lock release. Check `Runner::status` and inspect the target. If every planned reversion was confirmed, the down is complete. Check the lock. If work remains, review a fresh plan with `DownCommand::To(version_to_keep)` against the original plan before confirming it.

A statement with an unknown outcome blocks `up` and `down` until a person resolves it. `RunError::StatementFailed` holds `revision`, the ledger revision after its outcome row: once a person has checked the target, pass it to `resolve`. An `answer.error_code` of 0 means that no answer came and the statement may still be running. With `None`, or for any other error, review `runner.status().await?`, inspect the target and verify that the run and all its queries have stopped. If the outcome row reached the ledger despite a lost reply, the statement may already be finished. Check the attempt before choosing a resolution.

Keep the statement, decision and `LedgerRevision` from that review together. Get the revision from that error or from `Status::revision()`. With `None`, stop and verify the ledger identity. After `RunError::LedgerChanged`, review the new status and target again. Never attach a fresh revision to an earlier decision.

```rust
use housemartin::{LedgerRevision, Resolution, RunError, Runner, StatementToResolve};

async fn record_review(
    runner: &Runner,
    statement: StatementToResolve,
    resolution: Resolution,
    revision: LedgerRevision,
) -> Result<(), RunError> {
    runner.resolve(statement, resolution, revision).await
}
```

After `Resolution::NotRun` the next `up` sends the statement again, and after `Resolution::Ran` it goes on after it. If a new file with an earlier version arrives while a migration is partly applied, `status` shows `pending-below-applied` for the earlier file. To run that file first, undo the effects of the interrupted attempt on the target and resolve each undone statement as not run. Review a fresh status after each resolution.

A killed run can leave its lock. Keep the entire `LockHolder` you inspected, including `id`, from `Runner::status` or `RunError::Locked`. When matching `RunError::Locked`, check the new `guarded` field. If it or `Status::is_guarded()` is true, wait for the release or takeover to finish. If interrupted, follow the [lock recovery steps](#lock-recovery). Only after a person verifies that the run and all its requests have stopped should the caller use `runner.unlock(&holder).await?`. Never clear a lock automatically.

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

The project's crates are on crates.io as `housemartin`, `housemartin-core`, `housemartin-macros` and `housemartin-cli`. Each is at version 0.0.0 there, a placeholder with no functionality. The install steps go here when the first version is released.

Two names are worth knowing now, because they differ:

- The command you type is `housemartin`, for example `housemartin check`.
- The package that installs that command is `housemartin-cli`. You name it once, in `cargo install housemartin-cli`. The package `housemartin` is the library that Rust programs depend on.

### The command line

The command line has eight commands so far: `new` writes the next migration file and `check` says whether the source is sound, and neither needs a server; `status` reads a server and shows what is applied, what is pending and who holds the lock; `history` shows every row of the ledger in order; `up` applies the pending migrations and `down` reverts applied ones; `resolve` records on a server whether a failed statement ran; and `unlock` clears the lock that a dead run left. Build the tool from this repository with `cargo build -p housemartin-cli`, which makes `target/debug/housemartin`, or run it with cargo:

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

The new file says where to write the up and the down. After that:

```text
$ housemartin check
the source is sound: 1 migration
```

`--source <folder>` names the source folder, and without it the folder is `migrations` in the folder that the tool runs in. `new` needs a sound source: write the migration that `new` made before you call `new` again, or the second call is refused with the error of the first file.

The status is 0 when the command did what was asked, 1 when it was refused or failed and 2 when it was typed wrong. An error goes to standard error as `error (<kind>): <message>`, where the kind is a stable name that a script can read. What was typed wrong gets the parser's own message there.

A program with a built-in source gets the commands from one line. It turns on the feature `cli` of `housemartin` in its manifest, and its `main` is this:

```rust
fn main() -> std::process::ExitCode {
    housemartin::command_line!(housemartin::source!("migrations"))
}
```

Such a program has `check`, `status`, `history`, `up`, `down`, `resolve` and `unlock`, and no `--source` and no `new`, because its source is inside it.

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
{"server":{"url":"http://localhost:8123","database":null},"ledger_database":"housemartin","revision":null,"lock":null,"lock_guarded":false,"migrations":[{"version":1,"name":"create_trades","file":"0001_create_trades.sql","state":"pending","reasons":[],"ahead":false}],"up":{"outcome":"apply","count":1}}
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

`down <count>` reverts that many migrations, and `down --to <version>` reverts every one above that version, `down --to 0` all of them. It first prints what it would send, the statements of each down as the ledger holds it, and then asks. Only the answer `yes` goes on:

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

Both `yes` and `--yes` confirm only the plan that `down` just printed. If another run changes the ledger before `down` takes the lock, the command stops with `down-changed`. Review the new plan before confirming again. A nonempty plan needs a visible, nonzero UUID for the ledger table. Without one, preparation stops with `ledger-not-identified`.

A script has no one to answer, so it gives `--yes`, which goes on with no question. Without `--yes`, when standard input is not a terminal, `down` prints its plan and is refused:

```text
error (confirmation-needed): the command asks before it changes the target, and standard input is not a terminal, so no one can answer and nothing was changed; run the command from a terminal, or give `--yes` to go on with no question
```

`down --dry-run` prints the plan and asks nothing. `up` and `down` take `--label <text>`, which the ledger records on every row of the run. When the result of a run cannot be printed, the command ends with `output-not-written` although the run may have been carried out: read a `status` to find out.

**Do not repeat a count after an interrupted down.** Suppose versions 1, 2 and 3 are applied. If `down 2` reverts version 3 and stops before starting version 2, another `down 2` could also revert version 1. Check `status` with the same source and server options, make sure the run and its last query have stopped, and inspect the target and ledger for unconfirmed changes. If the original goal still holds, review `down --to 1 --dry-run`. Compare the preview with the original plan. Only version 2 should remain. If all closing rows were confirmed and only the lock release failed, check the lock. The down is complete.

A failed parse check sends no migration statement for execution. If the server refuses the final parse request with a nonzero error code, the error is `statement-not-parsed`. Check the SQL and the database user's limits, including `max_query_size`. A failed request without a code, including a missing reply, gives `request-failed`. Neither failure calls for a manual revert or `resolve`, including when previewing a stored down.

Each attempt to send a migration statement gets its own query id. A later attempt gets a different id, even for the same statement. Use the original id to check for a running query before resolving an unknown outcome.

When the server answers a statement with an error and the ledger revision is available, `up` and `down` give the two `resolve` commands under the error. Here statement 2 of migration 2 misspells the table `trades` as `tradez` (ClickHouse 27.1.1.785, 30 December 2026):

```text
$ housemartin up --url http://localhost:8123
error (statement-failed): statement 2 of the up of migration 2 (`add_venue`) failed: Code: 60. DB::Exception: Could not find table: tradez. (UNKNOWN_TABLE) (version 27.1.1.785 (official build))
Its query id is `housemartin-8`. No `up` or `down` runs until `resolve` records whether it ran: version 2, section up, position 2
hint: if the statement could have changed something before it failed, or left work running, check the target first. Then record whether it ran:
  housemartin resolve --migration 2 --section up --statement 2 --at 182df07e-0354-4681-a7e4-50c643fff7df:9 --url http://localhost:8123 --not-run
  housemartin resolve --migration 2 --section up --statement 2 --at 182df07e-0354-4681-a7e4-50c643fff7df:9 --url http://localhost:8123 --ran
```

The misspelled table changed nothing, so paste the `--not-run` line, correct the statement in its file and run `up` again. Use `--ran` only after confirming the effect on the target.

After a lost reply, an unconfirmed outcome write or a lost lock with a statement in flight, and whenever a row followed the failure, run `status` with the same server, database and source. A lost reply can hide a successful write. Verify that the run and query have stopped, check the lock and guard, and inspect what actually changed. A server error alone cannot tell you whether the statement ran.

```text
$ housemartin status --url http://localhost:8123
```

If a statement still waits, the ledger revision is available and status saw no lock or guard, status offers both choices. For example, after verifying that statement 2 never ran, use the `--not-run` command from the reviewed status. Use `--ran` only after confirming the effects. Keep the same credentials and connection settings, including any environment variables. Here `$reviewed` holds the value you inspected.

```text
$ housemartin resolve --migration 1 --section up --statement 2 --at "$reviewed" --url http://localhost:8123 --not-run
server: http://localhost:8123
recorded statement 2 of the up of migration 1 as not run
the next up sends the statement again
```

Use the exact `--at` value from the review, shown as `ledger revision` or `revision` in `status --json`. It combines the table UUID and the last sequence number. An absent or unverifiable revision appears as `unavailable` or JSON `null`. Verify the ledger identity before proceeding. Any new row or a different ledger invalidates a copied command. On `ledger-changed`, inspect status and the target again. Never update `--at` automatically or retry an unconfirmed write.

For a deliberate repair of a finished statement or work already done on a stored down, verify the exact SQL and its effects and supply the revision from that review. A failed parse check alone calls for no resolution.

`resolve` only records: it sends no statement of a migration. `--label <text>` puts a text of your own on the row of the ledger. The text that `resolve` prints is for people and may change.

Use `housemartin unlock` only after checking the [lock and outstanding requests](#lock-recovery). It shows the lock before asking for `yes`. A script needs `--lock-id <ID>` supplied by the person who inspected the lock. Find the ID in `status`, `status --json` at `lock.id`, or the `locked` error. Two runs can have the same time. The optional `--since "<time>"` checks the time as well and is refused on its own. There is no `--yes`. Use `--label <text>` to label the row.

A command that needs a server is told it in the same way in the tool and in a program with a built-in source. A flag wins over its variable:

| Option | Variable | When neither is given |
| --- | --- | --- |
| `--url <address>` | `HOUSEMARTIN_URL` | `http://localhost:8123` |
| `--user <name>` | `HOUSEMARTIN_USER` | no user is named, and the server takes the user `default` |
| `--database <name>` | `HOUSEMARTIN_DATABASE` | no database is named, and the server takes the one that the address names with `?database=`, else the default database of the user |

What the server takes when nothing is named was checked with ClickHouse 27.1.1.785 on 23 December 2026.

The password is never a flag, so that it stays out of the history of a shell. It is the variable `HOUSEMARTIN_PASSWORD`, or with `--ask-password` the answer to a question on the terminal, which does not show what is typed. An address that holds a user name or a password is refused. An address whose query holds anything but a database is refused too, because the command line sends no other part of a query to the server.

An address starts with `http://` or `https://`. An `https://` address is spoken to over TLS with the root certificates of the system, and there is nothing more to set. The variables `SSL_CERT_FILE` and `SSL_CERT_DIR` name certificates to use in place of the system's (checked in the source of `rustls-native-certs` 0.8.5 on 23 December 2026). When the system gives no certificate that can be used, the command ends with `no-root-certificates`. An `http://` address needs no certificate.

No test covers a run over HTTPS that succeeds, because the test server has no certificate. A test shows that an `https://` address is spoken to over TLS, by the error of a server that speaks plain HTTP. One `status` over HTTPS that succeeded was made by hand on 23 December 2026, on macOS 27.2.1 with ClickHouse 27.1.1.785, `clickhouse` 0.15.3 and `rustls` 0.23.49: the certificate of the server was signed by a throwaway authority, and `SSL_CERT_FILE` named the certificate of that authority. Without `SSL_CERT_FILE` the same command was refused with `invalid peer certificate: UnknownIssuer`.

A program that turns `cli` on gets the client with TLS also for its own code. `Client::default()` of `clickhouse` 0.15.3 then panics on a machine with no root certificate that can be used, also for an `http://` address (checked on 23 December 2026). The command line itself never does.

### Read the recorded attempts

`history` shows every row of the ledger in order, with the server's time in UTC, the database user, the build and the label. It only reads, and it works while the lock is held. The first command prints text, and the second prints one JSON object:

```text
$ housemartin history --url http://localhost:8123
$ housemartin history --url http://localhost:8123 --json
```

Both forms leave out statement text, stored downs and messages, and `--details` adds them. Keep that output private, because a statement and a message of the server can hold secrets. `runner.history().await?` returns the same rows to a Rust program, with everything that `--details` shows.

Each `started` row carries the query id of that attempt, made of the name of the ledger's database and the sequence number of the row, such as `housemartin-41`. With that id you find the attempt on the server. A start with no outcome row directly after it is marked `no recorded outcome` in the text and `"missing_outcome":true` in the JSON. The mark says nothing about whether the statement took effect.

When an unfinished migration file stops a command with `empty-up`, finish the file or move it out of the folder.

### Lock recovery

**Stop all writers before upgrading**, including scheduled jobs, recovery commands and programs with built-in migrations. Wait for all requests to finish and replace every older writer before resuming. Older writers can ignore the guard. Give writers `CREATE TABLE`, `DROP TABLE` and `SELECT` for both `lock` and `lock_guard` in the ledger database, in addition to the [ledger permissions](docs/format.md#the-ledgers-database-and-table).

On one server, a guard prevents two operators from replacing or releasing the same lock at once. It never expires. A missing reply can hide a completed change or a request still in flight. **Never retry an uncertain change or remove a guard just because the lock looks old.** Clearing a live writer's lock can still let it write the same sequence number as another run.

1. Verify the server, ledger database and current database. Check `status`. Stop new runs and prove that every earlier run, operator and query has stopped, including requests queued in clients or proxies. Check deployment records and [system.processes](https://clickhouse.com/docs/operations/system-tables/processes). An empty list alone cannot rule out a delayed request. If there is any uncertainty, leave the tables alone.
2. With an account that sees both tables, inspect their definitions and comments, the ledger's last rows and the target. For the default ledger database, use `SHOW TABLES FROM housemartin` and `SHOW CREATE TABLE housemartin.lock` or `SHOW CREATE TABLE housemartin.lock_guard` for each present table. Check the guard even when there is no lock. A held guard appears in the text of `status` and as `lock_guarded: true` in its JSON. A status reader needs `SELECT` on each of `ledger`, `lock` and `lock_guard` that exists. Save this evidence. An `unlocked` row records the original lock comment and ID. An interrupted takeover may have replaced the lock without writing that row.
3. If `lock_guard` is present, verify that it is the tool's guard and the change is no longer in progress. Restore any missing permissions. With writers still stopped, have **one** operator remove only that guard using `DROP TABLE housemartin.lock_guard` in this example. If the reply is lost, return to step 1. A delayed acquisition may have left a new lock without applying any migration.
4. Read `status` again. With no lock, there is nothing to unlock. For a verified stale lock with an ID, run `unlock` and confirm the inspected ID. If it changed, stop and investigate the new holder. A new unlock records the lock it actually clears. It cannot reconstruct a missing earlier row.
5. For `lock-not-identified`, investigate malformed or unfamiliar metadata first. Only for a verified pre-upgrade `lock` with no ID, while all writers and requests are still stopped, archive the comment and have one operator remove that table with `DROP TABLE housemartin.lock`. This manual step writes no ledger row. Never invent an ID or use a time to clear it.
6. Verify the tables, target and ledger again. Resolve any unfinished statement only after checking what ran. Resume with updated writers.

Use the actual ledger database in place of `housemartin`. The [lock tests](crates/housemartin/tests/integration/run/lock.rs) and [unlock tests](crates/housemartin/tests/integration/run/unlock.rs) exercise these failure and recovery paths on ClickHouse 27.1.1.785 (30 December 2026).

### Recovering an older ledger

`ledger-not-bound` means the runner cannot verify which current database belongs to this ledger. **Never guess from the database selected now.** Check that the account can read the ledger and see its comment in `system.tables`. If the comment is hidden, malformed or uses an unfamiliar version, investigate that first. The steps below are only for an older ledger with no binding.

1. Stop all writers, including scheduled jobs and programs with built-in migrations. Make sure no run or migration statement is still active. Back up the ledger, including its table definition. Keep all writers stopped until verification is complete.
2. Identify the original server, ledger database and current database from deployment records. Check the ledger's statements, including any unfinished attempts, against the actual tables. A qualified name such as `market.trades` alone cannot reveal the current database. Stop if the evidence is incomplete or conflicting.
3. Connect to that server with the verified current database selected. In this example the ledger is in `housemartin` and the current database is `default`. Check the result of `currentDatabase()`, the absence of a binding and constraint, and the ledger history before making any change.

   ```sql
   SELECT currentDatabase();
   SHOW CREATE TABLE housemartin.ledger;
   SELECT seq, kind, version, section, position, text, down
   FROM housemartin.ledger ORDER BY seq;
   ```

4. With permission to alter the table, add both safeguards together. Substitute the ledger database and the verified name in both places it appears. For names requiring escaping, bind the name and the JSON comment as separate string values with your client.

   ```sql
   ALTER TABLE housemartin.ledger
       ADD CONSTRAINT housemartin_database CHECK currentDatabase() = 'default',
       MODIFY COMMENT '{"housemartin:database:v1":"default"}';
   ```

5. Repeat the reads above. Check that both additions are present and the rows are unchanged. Run `housemartin status --database default` with the same server and source, and verify the reported state. Resume only with updated tools and programs. An older writer cannot insert rows from another database, but it can still show a wrong plan or take a lock.

Checked on ClickHouse 27.1.1.785 on 26 December 2026 with the [ledger tests](crates/housemartin/tests/integration/run/ledger_database.rs). The [database binding](docs/format.md#the-database-binding) checks a name. It cannot detect a database recreated under the same name.

## Working on it

You need four things: Rust from [rustup](https://rustup.rs), which installs the version that `rust-toolchain.toml` names, the C compiler that it needs to link, [just](https://github.com/casey/just) and [pre-commit](https://pre-commit.com). The build uses the C compiler too, because the TLS library of the command line compiles C code.

```sh
just setup    # install the git hooks, once after you clone
just check    # run the checks to pass before you open a pull request
just          # list the other recipes
```

CI runs `just ci` on every pull request. That adds a secret scan of the history, a dependency audit, mutation tests, a check of line coverage and the tests that need a real ClickHouse server. CI installs the tools for those and starts a server, so you do not have to. To run `just ci` yourself you need the tools and a server.

| Path | Holds |
| --- | --- |
| `crates/housemartin` | The library that programs depend on |
| `crates/housemartin-core` | The rules, with no input or output |
| `crates/housemartin-macros` | Compile-time support for building migrations into a binary |
| `crates/housemartin-cli` | The standalone `housemartin` binary |
| `docs/adr/` | One short record for each design decision |
| `docs/format.md` | The format of a source, of the ledger, of a plan, of a run and of the command line, which every implementation follows |
| `conformance/` | Test cases written as data, for every implementation |
| `CONTEXT.md` | The words the project uses, with one meaning each |
| `justfile` | The everyday commands |

`housemartin-core` reads a source and its settings, and gives each migration its checksum, the statements of its up and either the statements of its down or the mark that it is irreversible. It also reads the rows of a ledger, given to it as data, and works out the state of each statement and migration. From a source, that state and a command, it makes the plan of an up or of a down: the statements to send, in order, and the row that closes each migration, or one error. It also lists every migration with its state. It also says whether a person may resolve a statement of a ledger. `housemartin` reads the files of a source from a folder, or has the macro of `housemartin-macros` put them into a binary, and carries such a plan out on one server: it creates the ledger, holds a lock, has the server parse every statement first, and records each statement as it sends it. It also records a person's resolve of a statement, clears a stale lock, reads the status and history of a target and makes a dry run of an `up` or of a `down`. `housemartin-cli` is the standalone tool: the command line with `check`, `new`, `status`, `history`, `up`, `down`, `resolve` and `unlock`.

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
