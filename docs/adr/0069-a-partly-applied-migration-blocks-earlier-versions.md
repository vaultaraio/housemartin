# 0069 A partly applied migration blocks earlier versions

Accepted 26 December 2026. Supersedes only which versions count for the order check in record 0004.

## Context
A statement can change the target before its migration is recorded as applied. If an earlier migration then runs, a retry skips that statement. The target can differ from one built in version order even when the ledger shows the same applied migrations and checksums.

## Decision
For both kinds of numbering, `up` refuses a pending migration of the source below the highest version that is applied or partly applied (record 0037). This includes versions above the limit of `up --to`. The error stays `pending-below-applied` and `highest_applied` holds that highest version.

## Consequences
- A partly applied migration never blocks its own retry. A statement waiting for a person still takes precedence.
- If a person undoes every effect of the attempt and resolves the statements as not run, the migration no longer blocks an earlier version.
