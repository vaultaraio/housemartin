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

After a statement failed, the error is followed by a hint with the two commands that record what happened, one with `--ran` and one with `--not-run`. Check the target first. `resolve` takes the statement as `--migration <version>`, `--section <up|down>` and `--statement <position>`, and `--label <text>` puts a text of your own on the row of the ledger. It sends no statement of a migration. Here the second statement of a migration inserts into a table that does not exist (captured with ClickHouse 27.1.1.785 on 23 December 2026):

```text
$ housemartin up --url http://localhost:8123
error (statement-failed): statement 2 of the up of migration 1 (`create_trades`) failed, with query id `housemartin-3`; the ledger records it as unknown, and no up or down runs until a person checks on the target whether the statement ran and records that with resolve, which takes version 1, section up and position 2; the server's answer: Code: 60. DB::Exception: Table market.quotes does not exist. Maybe you meant system.quotas?. (UNKNOWN_TABLE) (version 27.1.1.785 (official build))
hint: check on the target whether the statement ran, then record it with one of these commands:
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
