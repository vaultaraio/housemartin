# housemartin-cli

The housemartin command-line tool. This package installs a command named `housemartin`.

It has seven commands so far: `new "<name>"` writes the next migration file into the source folder, `check` says whether the source is sound, `status` shows what is applied, what is pending and who holds the lock, as text or with `--json` as one JSON object, `up` applies the pending migrations, `down <count>` or `down --to <version>` reverts applied ones, `resolve` records whether a failed statement ran, and `unlock` clears the lock that a dead run left. `new` and `check` need no server. The source folder is `migrations` in the folder that the tool runs in, or the one that `--source <folder>` names.

`up` and `down` take `--dry-run`, which prints each statement that would be sent and changes nothing, and `--label <text>`, which the ledger records. `down` prints its plan and asks before it reverts; only the answer `yes` goes on, and a script gives `--yes`:

```text
$ housemartin down 1 --yes --url http://localhost:8135
server: http://localhost:8135
would revert 1 create_trades
  statement 1:
    DROP DATABASE market
would revert 1 migration
reverted 1 create_trades
reverted 1 migration
```

After a statement failed, check the target, then name the statement with `--migration <version>`, `--section <up|down>` and `--statement <position>`, and say what you found with `--ran` or `--not-run`. `--label <text>` puts a text of your own on the row of the ledger. `resolve` sends no statement of a migration:

```text
$ housemartin resolve --migration 1 --section up --statement 2 --not-run --url http://localhost:8136
server: http://localhost:8136
recorded statement 2 of the up of migration 1 as not run
the next up sends the statement again
```

A run that was killed leaves its lock. Make sure first that no run is alive, because `unlock` cannot check it. `unlock` shows the lock and asks, and only the answer `yes` goes on. `--since "<time>"` names the lock by its time, and then nothing is asked. It is for a script: the person who made sure that no run is alive gives the script the time, and a script must not read the time and pass it on by itself. Here that person gave the time:

```text
$ housemartin unlock --since "2026-12-23 21:44:04.497" --url http://localhost:8137
server: http://localhost:8137
lock: held by user `default` since 2026-12-23 21:44:04.497 UTC, build `housemartin 0.0.0`, label ``
make sure that no run is alive: unlock cannot check it, and clearing the lock of a live run can leave a ledger that every later run refuses
cleared the lock; the ledger holds a row `unlocked` for it
```

A command that needs a server is told its server with `--url` (or the variable `HOUSEMARTIN_URL`, else `http://localhost:8123`), `--user` (`HOUSEMARTIN_USER`) and `--database` (`HOUSEMARTIN_DATABASE`). A flag wins over its variable. The password is never a flag: it is `HOUSEMARTIN_PASSWORD`, or with `--ask-password` a hidden question on the terminal. An `https://` address uses the root certificates of the system.

Build it from the repository with `cargo build -p housemartin-cli`, which makes `target/debug/housemartin`. The build uses the C compiler that the Rust toolchain needs to link, because the TLS library of the command line compiles C code.

**The 0.0.0 release on crates.io is a placeholder.** It holds the name while the first version of housemartin is built, and it has no functionality. Do not depend on it yet.

housemartin is a tool for schema migrations on ClickHouse, written in Rust: a library, a command-line tool, and a written format that other languages can implement.

The design and the source are at <https://github.com/vaultaraio/housemartin>.

## License

Licensed under either of the Apache License, Version 2.0 or the MIT license, at your option.

## Trademark

ClickHouse is a trademark of ClickHouse, Inc. housemartin is an independent project. It is not affiliated with or endorsed by ClickHouse, Inc.
