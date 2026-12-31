# Recovery

ClickHouse schema changes are not transactional, so a migration can stop partway. housemartin writes a row to the ledger before it sends each statement and after the server answers, so the ledger says where a run stopped. This page has the steps for each case. The [README](../README.md#when-something-fails) has the short version of the common ones.

Two commands show what happened, and both only read:

- `status` shows what is applied, what is pending and what stopped partway, who holds the lock, and each reason that an `up` would be refused.
- `history` shows every row of the ledger in order, with the query id of each attempt.

Run them with the same server, database, user and source as the run that stopped.

## A statement that the server answered with an error

When the server answers a statement with an error and the ledger revision is available, `up` and `down` give the two `resolve` commands under the error. Here statement 2 of migration 2 misspells the table `trades` as `tradez` (ClickHouse 27.1.1.785, 31 December 2026):

```text
$ housemartin up --url http://localhost:8123
error (statement-failed): statement 2 of the up of migration 2 (`add_venue`) failed: Code: 60. DB::Exception: Could not find table: tradez. (UNKNOWN_TABLE) (version 27.1.1.785 (official build))
Its query id is `housemartin-8`. No `up` or `down` runs until `resolve` records whether it ran: version 2, section up, position 2
hint: if the statement could have changed something before it failed, or left work running, check the target first. Then record whether it ran:
  housemartin resolve --migration 2 --section up --statement 2 --at 182df07e-0354-4681-a7e4-50c643fff7df:9 --url http://localhost:8123 --not-run
  housemartin resolve --migration 2 --section up --statement 2 --at 182df07e-0354-4681-a7e4-50c643fff7df:9 --url http://localhost:8123 --ran
```

The misspelled table changed nothing, so paste the `--not-run` line, correct the statement in its file and run `up` again. Use `--ran` only after confirming the effect on the target.

An answer with an error does not prove that the work of the statement ended. A mutation that the server answered with code 341 stayed unfinished in `system.mutations` (ClickHouse 27.1.1.785, 30 December 2026, [a test](../crates/housemartin/tests/integration/run/failure.rs)). If the statement could have changed something before it failed, or left work running, check the target before you choose.

A printed command works once. Any row that follows the failure makes it stale, and it is then refused with `ledger-changed`. Run `status` for the commands that fit the ledger as it is now.

From Rust:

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

After `Resolution::NotRun` the next `up` sends the statement again, and after `Resolution::Ran` it goes on after it.

## A statement with no answer, and every other unknown outcome

After a lost reply, an unconfirmed outcome write or a lost lock with a statement in flight, and whenever a row followed the failure, run `status` with the same server, database and source. A lost reply can hide a successful write. Verify that the run and query have stopped, check the lock and guard, and inspect what actually changed. A server error alone cannot tell you whether the statement ran.

```text
$ housemartin status --url http://localhost:8123
```

Each attempt to send a migration statement gets its own query id. A later attempt gets a different id, even for the same statement. Use the original id to check for a running query before resolving an unknown outcome. `history` shows the id on each `started` row, and marks a start that has no outcome row directly after it. The mark says nothing about whether the statement took effect.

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

## An earlier file that arrives while a migration is partly applied

If a new file with an earlier version arrives while a migration is partly applied, `status` shows `pending-below-applied` for the earlier file. To run that file first, undo the effects of the interrupted attempt on the target and resolve each undone statement as not run. Review a fresh status after each resolution.

## A down that stopped partway

**Do not repeat a count after an interrupted down.** Suppose versions 1, 2 and 3 are applied. If `down 2` reverts version 3 and stops before starting version 2, another `down 2` could also revert version 1. Check `status` with the same source and server options, make sure the run and its last query have stopped, and inspect the target and ledger for unconfirmed changes. If the original goal still holds, review `down --to 1 --dry-run`. Compare the preview with the original plan. Only version 2 should remain. If all closing rows were confirmed and only the lock release failed, check the lock. The down is complete.

From Rust: after a down accepts its plan under the lock, `Runner::down` and `PreparedDown::execute` report a failure as `RunError::DownInterrupted`. Match its boxed `error` for the original cause. `kind()` still gives that cause’s kind. `reverted` lists the versions whose closing rows this run confirmed, `planned` counts the original migrations, and `version_to_keep` is the highest applied version the plan would leave, or 0 for none. A lost reply can hide a successful write or lock release. Check `Runner::status` and inspect the target. If every planned reversion was confirmed, the down is complete. Check the lock. If work remains, review a fresh plan with `DownCommand::To(version_to_keep)` against the original plan before confirming it.

## A down whose plan changed before it ran

Both `yes` and `--yes` confirm only the plan that `down` just printed. If another run changes the ledger before `down` takes the lock, the command stops with `down-changed`. Review the new plan before confirming again. A nonempty plan needs a visible, nonzero UUID for the ledger table. Without one, preparation stops with `ledger-not-identified`.

## A parse check that failed

A failed parse check sends no migration statement for execution. If the server refuses the final parse request with a nonzero error code, the error is `statement-not-parsed`. Check the SQL and the database user's limits, including `max_query_size`. A failed request without a code, including a missing reply, gives `request-failed`. Neither failure calls for a manual revert or `resolve`, including when previewing a stored down.

## A lock that a dead run left

A killed run leaves its lock, and a lock never expires. Use `housemartin unlock` only after checking the [lock and outstanding requests](#lock-recovery). It shows the lock before asking for `yes`. A script needs `--lock-id <ID>` supplied by the person who inspected the lock. Find the ID in `status`, `status --json` at `lock.id`, or the `locked` error. Two runs can have the same time. The optional `--since "<time>"` checks the time as well and is refused on its own. There is no `--yes`. Use `--label <text>` to label the row.

From Rust: a killed run can leave its lock. Keep the entire `LockHolder` you inspected, including `id`, from `Runner::status` or `RunError::Locked`. When matching `RunError::Locked`, check the `guarded` field. If it or `Status::is_guarded()` is true, wait for the release or takeover to finish. If interrupted, follow the [lock recovery steps](#lock-recovery). Only after a person verifies that the run and all its requests have stopped should the caller use `runner.unlock(&holder).await?`. Never clear a lock automatically.

## Lock recovery

A writer needs `CREATE TABLE`, `DROP TABLE` and `SELECT` for both `lock` and `lock_guard` in the ledger database, in addition to the [ledger permissions](format.md#the-ledgers-database-and-table).

On one server, a guard prevents two operators from replacing or releasing the same lock at once. It never expires. A missing reply can hide a completed change or a request still in flight. **Never retry an uncertain change or remove a guard just because the lock looks old.** Clearing a live writer's lock can still let it write the same sequence number as another run.

1. Verify the server, ledger database and current database. Check `status`. Stop new runs and prove that every earlier run, operator and query has stopped, including requests queued in clients or proxies. Check deployment records and [system.processes](https://clickhouse.com/docs/operations/system-tables/processes). An empty list alone cannot rule out a delayed request. If there is any uncertainty, leave the tables alone.
2. With an account that sees both tables, inspect their definitions and comments, the ledger's last rows and the target. For the default ledger database, use `SHOW TABLES FROM housemartin` and `SHOW CREATE TABLE housemartin.lock` or `SHOW CREATE TABLE housemartin.lock_guard` for each present table. Check the guard even when there is no lock. A held guard appears in the text of `status` and as `lock_guarded: true` in its JSON. A status reader needs `SELECT` on each of `ledger`, `lock` and `lock_guard` that exists. Save this evidence. An `unlocked` row records the original lock comment and ID. An interrupted takeover may have replaced the lock without writing that row.
3. If `lock_guard` is present, verify that it is the tool's guard and the change is no longer in progress. Restore any missing permissions. With writers still stopped, have **one** operator remove only that guard using `DROP TABLE housemartin.lock_guard` in this example. If the reply is lost, return to step 1. A delayed acquisition may have left a new lock without applying any migration.
4. Read `status` again. With no lock, there is nothing to unlock. For a verified stale lock with an ID, run `unlock` and confirm the inspected ID. If it changed, stop and investigate the new holder. A new unlock records the lock it actually clears. It cannot reconstruct a missing earlier row.
5. For `lock-not-identified`, investigate malformed or unfamiliar metadata first. Only when the table is verified to be a lock of this tool whose comment holds no ID, and all writers and requests are still stopped, archive the comment and have one operator remove that table with `DROP TABLE housemartin.lock`. This manual step writes no ledger row. Never invent an ID or use a time to clear it.
6. Verify the tables, target and ledger again. Resolve any unfinished statement only after checking what ran. Then let the writers run again.

Use the actual ledger database in place of `housemartin`. The [lock tests](../crates/housemartin/tests/integration/run/lock.rs) and [unlock tests](../crates/housemartin/tests/integration/run/unlock.rs) exercise these failure and recovery paths on ClickHouse 27.1.1.785 (30 December 2026).

## A ledger of another database

**Keep the same current database for every command that shares a ledger.** A new ledger records the name the server selected, including a user's default. The runner keeps it for the command. If you get `database-differs`, check the server and ledger, then select the original database with `client.with_database("default")` or `--database default`, replacing `default` with the recorded name. Giving the same data a fresh ledger can apply migrations twice. SQL can still name other databases. If you get `ledger-not-bound`, see [a ledger with no binding](#a-ledger-with-no-binding).

## A ledger with no binding

`ledger-not-bound` means the runner cannot verify which current database belongs to this ledger. **Never guess from the database selected now.** Check that the account can read the ledger and see its comment in `system.tables`. If the comment is hidden, malformed or uses an unfamiliar version, investigate that first. The steps below are only for a ledger whose table has no binding at all, for example after its comment was removed.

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

5. Repeat the reads above. Check that both additions are present and the rows are unchanged. Run `housemartin status --database default` with the same server and source, and verify the reported state. Then let the writers run again.

Checked on ClickHouse 27.1.1.785 on 26 December 2026 with the [ledger tests](../crates/housemartin/tests/integration/run/ledger_database.rs). The [database binding](format.md#the-database-binding) checks a name. It cannot detect a database recreated under the same name.

## An unfinished migration file

When an unfinished migration file stops a command with `empty-up`, finish the file or move it out of the folder.
