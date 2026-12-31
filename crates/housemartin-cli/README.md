# housemartin-cli

The housemartin command-line tool. This package installs a command named `housemartin`.

It has eight commands so far: `new "<name>"` writes the next migration file into the source folder, `check` says whether the source is sound, `status` shows what is applied, what is pending and who holds the lock, as text or with `--json` as one JSON object, `history` shows every row of the ledger in order, `up` applies the pending migrations, `down <count>` or `down --to <version>` reverts applied ones, `resolve` records whether a failed statement ran, and `unlock` clears the lock that a dead run left. `new` and `check` need no server. The source folder is `migrations` in the folder that the tool runs in, or the one that `--source <folder>` names.

`history [--json] [--details]` shows every row of the ledger in order. It only reads, and it works while the lock is held. It leaves out statement text, stored downs and messages unless `--details` asks for them, and that output can hold secrets, so keep it private. When an unfinished migration file stops a command with `empty-up`, finish the file or move it out of the folder.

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

When the server answers a statement with an error and the ledger revision is available, `up` and `down` give the two `resolve` commands under the error: after a check of the target, run the one that fits, correct the statement if need be and run the command again. After a lost reply, an unconfirmed outcome write or a lost lock with a statement in flight, and whenever a row followed the failure, run `status` with the same server, database and source. A lost reply can hide a successful write. Verify that the run and query have stopped, check the lock and guard, and inspect what actually changed. A server error alone cannot tell you whether the statement ran.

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

For a deliberate repair of a finished statement or work already done on a stored down, verify the exact SQL and its effects and supply the revision from that review. A failed parse check alone calls for no resolution. `--label <text>` records a label with the decision.

Before using `housemartin unlock`, check `status`. A held guard (`lock_guarded` in JSON) can outlive the lock. A status reader needs `SELECT` on each of `ledger`, `lock` and `lock_guard` that exists. Stop all older writers before upgrading. For an interrupted release or takeover, or a lock without an ID, follow the [lock recovery steps](https://github.com/vaultaraio/housemartin#lock-recovery).

Verify that the holder and its outstanding requests have stopped. Inspect the lock ID (`lock.id` in JSON). Confirm the displayed lock with `yes`, or pass the inspected ID to a script as `--lock-id <ID>`. Two runs can start in the same millisecond. The optional `--since "<time>"` checks the time too and is refused by itself. Never have a script fetch an ID and clear a lock automatically.

A command that needs a server is told its server with `--url` (or the variable `HOUSEMARTIN_URL`, else `http://localhost:8123`), `--user` (`HOUSEMARTIN_USER`) and `--database` (`HOUSEMARTIN_DATABASE`). A flag wins over its variable. The password is never a flag: it is `HOUSEMARTIN_PASSWORD`, or with `--ask-password` a hidden question on the terminal. An `https://` address uses the root certificates of the system. An address whose query holds anything but a database is refused, because the command line sends no other part of a query to the server.

Build it from the repository with `cargo build -p housemartin-cli`, which makes `target/debug/housemartin`. The build uses the C compiler that the Rust toolchain needs to link, because the TLS library of the command line compiles C code.

**The 0.0.0 release on crates.io is a placeholder.** It holds the name while the first version of housemartin is built, and it has no functionality. Do not depend on it yet.

housemartin is a tool for schema migrations on ClickHouse, written in Rust: a library, a command-line tool, and a written format that other languages can implement.

The design and the source are at <https://github.com/vaultaraio/housemartin>.

## License

Licensed under either of the Apache License, Version 2.0 or the MIT license, at your option.

## Trademark

ClickHouse is a trademark of ClickHouse, Inc. housemartin is an independent project. It is not affiliated with or endorsed by ClickHouse, Inc.
