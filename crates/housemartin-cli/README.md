# housemartin-cli

The housemartin command-line tool. This package installs a command named `housemartin`.

It has seven commands so far: `new "<name>"` writes the next migration file into the source folder, `check` says whether the source is sound, `status` shows what is applied, what is pending and who holds the lock, as text or with `--json` as one JSON object, `up` applies the pending migrations, `down <count>` or `down --to <version>` reverts applied ones, `resolve` records whether a failed statement ran, and `unlock` clears the lock that a dead run left. `new` and `check` need no server. The source folder is `migrations` in the folder that the tool runs in, or the one that `--source <folder>` names.

`up` and `down` take `--dry-run`, which prints each statement that would be sent and changes nothing, and `--label <text>`, which the ledger records. `down` prints its plan and asks before it reverts; only the answer `yes` goes on, and a script gives `--yes`:

```text
$ housemartin down 1 --yes --url http://localhost:8123
server: http://localhost:8123
would revert 1 create_trades
  statement 1:
    DROP DATABASE market
would revert 1 migration
reverted 1 create_trades
reverted 1 migration
```

**Do not repeat a count after an interrupted down.** Suppose versions 1, 2 and 3 are applied. If `down 2` reverts version 3 and stops before starting version 2, another `down 2` could also revert version 1. Check `status` with the same source and server options, make sure the run and its last query have stopped, and inspect the target and ledger for unconfirmed changes. If the original goal still holds, review `down --to 1 --dry-run`. Compare the preview with the original plan. Only version 2 should remain. If all closing rows were confirmed and only the lock release failed, check the lock. The down is complete.

A failed parse check sends no migration statement for execution. If the server refuses the final parse request with a nonzero error code, the error is `statement-not-parsed`. Check the SQL and the database user's limits, including `max_query_size`. A failed request without a code, including a missing reply, gives `request-failed`. Neither failure calls for a manual revert or `resolve`, including when previewing a stored down.

After a statement sent for execution fails, the error is followed by a hint with the two commands that record what happened, one with `--ran` and one with `--not-run`. Check the target first. `resolve` takes the statement as `--migration <version>`, `--section <up|down>` and `--statement <position>`, and `--label <text>` puts a text of your own on the row of the ledger. It sends no statement of a migration. Here the second statement of a migration inserts into a table that does not exist (server answer captured with ClickHouse 27.1.1.785 on 23 December 2026, shown with the current message).

```text
$ housemartin up --url http://localhost:8123
error (statement-failed): statement 2 of the up of migration 1 (`create_trades`) has query id `housemartin-3`. The ledger records its outcome as unknown. Check `status` and inspect the target. Once the query has stopped, record what happened with `resolve` using version 1, section up and position 2. The request failed with Code: 60. DB::Exception: Table market.quotes does not exist. Maybe you meant system.quotas?. (UNKNOWN_TABLE) (version 27.1.1.785 (official build))
hint: check status and inspect the target. Make sure no run is active and the statement has stopped. If it still needs a resolution, record what happened:
  housemartin resolve --migration 1 --section up --statement 2 --url http://localhost:8123 --ran
  housemartin resolve --migration 1 --section up --statement 2 --url http://localhost:8123 --not-run
```

The statement did not run, so the second command is the one to type:

```text
$ housemartin resolve --migration 1 --section up --statement 2 --url http://localhost:8123 --not-run
server: http://localhost:8123
recorded statement 2 of the up of migration 1 as not run
the next up sends the statement again
```

A run that was killed leaves its lock. Make sure first that no run is alive, because `unlock` cannot check it. `unlock` shows the lock and asks, and only the answer `yes` goes on. The error `locked` and `status` print the whole `unlock` command, with the time of the lock, as a hint. `--since "<time>"` names the lock by its time, and then nothing is asked. A script needs it: the person who made sure that no run is alive gives the script the time, and a script must not read the time and pass it on by itself. Here that person gave the time:

```text
$ housemartin unlock --since "2026-12-23 21:44:04.497" --url http://localhost:8123
server: http://localhost:8123
lock: held by user `default` since 2026-12-23 21:44:04.497 UTC, build `housemartin 0.0.0`, label ``
make sure that no run is alive: unlock cannot check it, and clearing the lock of a live run can leave a ledger that every later run refuses
cleared the lock; the ledger holds a row `unlocked` for it
```

A command that needs a server is told its server with `--url` (or the variable `HOUSEMARTIN_URL`, else `http://localhost:8123`), `--user` (`HOUSEMARTIN_USER`) and `--database` (`HOUSEMARTIN_DATABASE`). A flag wins over its variable. The password is never a flag: it is `HOUSEMARTIN_PASSWORD`, or with `--ask-password` a hidden question on the terminal. An `https://` address uses the root certificates of the system. An address whose query holds anything but a database is refused, because the command line sends no other part of a query to the server.

Build it from the repository with `cargo build -p housemartin-cli`, which makes `target/debug/housemartin`. The build uses the C compiler that the Rust toolchain needs to link, because the TLS library of the command line compiles C code.

**The 0.0.0 release on crates.io is a placeholder.** It holds the name while the first version of housemartin is built, and it has no functionality. Do not depend on it yet.

housemartin is a tool for schema migrations on ClickHouse, written in Rust: a library, a command-line tool, and a written format that other languages can implement.

The design and the source are at <https://github.com/vaultaraio/housemartin>.

## License

Licensed under either of the Apache License, Version 2.0 or the MIT license, at your option.

## Trademark

ClickHouse is a trademark of ClickHouse, Inc. housemartin is an independent project. It is not affiliated with or endorsed by ClickHouse, Inc.
