# 0079 The lock has no guard and no ID

Accepted 31 December 2026. Supersedes the lock ID, the guard, the kinds, status, hint and manual recovery of record 0073.

## Context
Record 0073 kept two writers from one sequence number. Since record 0078 the server keeps one row for each number, and a writer whose row is not its own stops. The guard and the ID cost a user two error kinds, a status field, an option, two rights and manual steps.

## Decision
- Remove the lock's ID and `--lock-id`, the table `lock_guard` and its checks, `lock-guarded`, `lock-not-identified`, `guarded`, `lock_guarded`, the manual steps, and the special case for a lost answer in an unlock.
- Keep from record 0073: binding and read access are checked before a takeover, `lock-differs` gives no unlock command, and no uncertain change of the lock is retried.
- The lock is again that of records 0016, 0064 and 0068.

## Consequences
- Two unlocks of one lock at the same moment can both end with an error although the lock is cleared.
- An unlock that arrives late can clear the lock of a newer run, which then stops with `lock-lost` and leaves at most one statement to resolve.
- Measured on ClickHouse 27.1.1.785 on 31 December 2026: 60 rounds of two unlocks at once each left one row `unlocked` and no lock, with one `Ok` and one error (`lock-not-released` 51, `lock-lost` 4, `unlock-not-recorded` 5). A late takeover left one statement to resolve in each of 5 runs.
