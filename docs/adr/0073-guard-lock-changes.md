# 0073 Guard lock changes on one server

Accepted 30 December 2026. Supersedes the lock identity, release, takeover, status and hint rules of 0016, 0054, 0064, 0065 and 0068 where they differ.

## Context
Two operators can name the same dead run. Another lock can appear between a check and a replacement or release. Even user, time, build and label together can repeat. Seeing a ledger comment proves nothing about access to its rows.

## Decision
- Give each acquisition a fresh opaque ID. Require that ID for unattended confirmation, compare all five fields and withhold unlock commands for mismatches, guarded locks and unconfirmed releases.
- Create an exclusive `lock_guard` before changing an existing lock. Check the holder again under it. For takeover, check binding and access to all required columns, then hold the guard through replacement, recording and release.
- Check for the guard before and after acquiring a new lock. Report it separately in status. A failed read of an existing guard stops the command.
- Never retry uncertain writes. Only confirmed guard contention permits another release attempt or another check after acquisition, up to four requests in all.

## Consequences
- Drain all older writers before upgrading. An unidentified lock or an abandoned guard needs [manual recovery](../../README.md#lock-recovery). A guard can outlive a lock.
- A person must still prove that the writer and all its requests have ended. A live writer can send a row after its last ownership check.
- Checked on ClickHouse 27.1.1.785 on 30 December 2026 with the [runner](../../crates/housemartin/tests/integration/run/) and [command line](../../crates/housemartin/tests/integration/command_line/) tests.
