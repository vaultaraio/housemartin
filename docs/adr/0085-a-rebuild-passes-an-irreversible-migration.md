# 0085 A rebuild passes an irreversible migration

Accepted 2 January 2027. Supersedes the consequence of record 0084 that an irreversible migration refuses a rebuild and, for a rebuild only, the consequence of record 0006 that a plan that would cross one is refused.

## Context
The first plan of a rebuild was the plan of `down --to 0` (record 0084), so one applied irreversible migration refused every rebuild of its target. A source with a backfill, an `INSERT INTO ... SELECT` that is marked irreversible, could never be rebuilt. The irreversible mark protects data, and the mark of a disposable target says that its data may be destroyed (record 0014). What an irreversible migration did to a table goes when the down of the migration that made the table drops it. Measured on ClickHouse 27.1.1.785 on 2 January 2027, with a source of nine migrations of which one is a backfill: the stored downs of the other eight, sent newest first with nothing sent for the backfill, left the database with no table, and all nine migrations applied again.

## Decision
- The first plan of a rebuild is the plan of `down --to 0` with one difference: an applied migration whose stored down is empty is in the plan with no statement and the closing row `reverted`. Nothing is sent for it, and its row is written in its turn, newest first with the others.
- A rebuild is never refused with `irreversible-migration`. Its other refusals stay: `target-protected` first, then `statement-waiting-for-a-person` and `migration-partly-applied`.
- A `down` is unchanged. An irreversible migration refuses it on every target, disposable or not.

## Consequences
- A rebuild still fails when an irreversible migration itself created something that no other down removes: that thing stays, and the `up` that follows fails on the statement that creates it again, unless that statement says `IF NOT EXISTS`. The error names the statement. On ClickHouse 27.1.1.785 on 2 January 2027 a `CREATE TABLE` of a table that exists answered code 57, and none with `IF NOT EXISTS`.
- It also fails when an irreversible migration removed something that an older down drops: that down fails, and the error names the statement. On the same version and date a `DROP TABLE` of a table that is gone answered code 60 and a `DROP COLUMN` of a column that is gone code 10, and neither failed with `IF EXISTS`. So the down of a table or a column that a later irreversible migration removes is written with `IF EXISTS`, so that a rebuild can pass it.
- There is no new error kind, option, text or kind of row. The ledger holds a `reverted` row for a migration for which nothing was sent.
- The rest of records 0084 and 0006 stands, and neither is edited.
