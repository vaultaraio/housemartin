# 0078 The server keeps one row for each sequence number

Accepted 31 December 2026. Supersedes the consequence of record 0038 that two runs can write one number, the known limit of record 0068 and, for the insert of a ledger row only, the rule of record 0073 never to retry an uncertain write.

## Context
Only the lock kept two writers from one number. Every command refuses a ledger with a repeated number until a person repairs it with SQL, and a ledger write with no answer stopped the run for a person. On a `MergeTree` table with `non_replicated_deduplication_window`, 30 inserts at once with one `insert_deduplication_token` stored 1 row on 26.3.88.4, 26.8.81.5, 26.10.43.7, 26.12.12.6 and 27.1.1.785 (30 December 2026). After a restart of the server an insert with an old token still stored nothing (the same day, tried on all but the last). On 27.1.1.785 (31 December 2026), 30 different rows with one token stored 1 (30 with no window stored all, 30 December 2026), every request got 200, a dropped row too with `"written_rows":"1"`, and the token stayed known after `DETACH` and `ATTACH`.

## Decision
- The ledger's table keeps a window of 10000, the default of a replicated table. Each row is inserted with its sequence number as decimal text as its token.
- `insert_deduplicate=1` goes beside it. On 27.1.1.785 (31 December 2026), two inserts with one token stored 1 row for a user whose profile sets `insert_deduplicate = 0`, with this setting or with the token alone, because the server reads `insert_deduplicate` only when `deduplicate_insert` is `backward_compatible_choice`. When the profile sets that too, the token alone stored 2 rows, and with `insert_deduplicate=1` it stored 1. An insert whose request turns deduplication off does not make its token known.
- The writer then reads the rows with that number and compares each column that it sent. Unless the only row is its own, the run ends with `lock-lost`. The read of the lock before each row stays (record 0068).
- An insert with no server error code is sent again with the same token, 3 sends at most with no pause. The server stores it once, so this is safe.

## Consequences
- A lost answer no longer stops a run, and a cleared lock can no longer leave two rows with one number. Each row costs one more request: a read of one row took 1.3 ms (median of 200, 27.1.1.785, 31 December 2026).
- A table with no window is not upgraded. Its server drops no repeat, so a send again after a lost answer can store a row twice.
- Known limits: two writers whose rows are equal in every column cannot tell them apart. A profile with `deduplicate_insert = 'disable'` turns the token off (27.1.1.785, 31 December 2026), and a writer that then finds two rows stops.
