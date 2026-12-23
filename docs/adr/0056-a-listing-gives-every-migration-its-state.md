# 0056 A listing gives every migration its state and never fails

Accepted 23 December 2026.

## Context
Record 0008 wants `status` to show what is applied, pending and failed. Record 0054 gives a status the plan of an `up` or its first error, so a refused plan leaves the pending migrations with no row in the ledger and the migrations ahead unlisted. A person then cannot see the whole picture.

## Decision
- The core gets a rule, the listing: every migration that the source holds, or that the ledger shows as applied or as stopped partway, with its name, its file, its state (`applied`, `partly-reverted`, `partly-applied` or `pending`, exactly one of them), its reasons and whether it is ahead. It never fails.
- The listing and the plan of an `up` use one set of checks: the plan takes its error from the reasons of the listing.
- A reason is the error that the plan would give. Each waiting statement gives one, and a changed done statement gives one, at its lowest position.
- A status returns the listing beside the plan. This record decides nothing about how it is printed.

## Consequences
- This lifts the limit that record 0054 states in its consequences. A refused plan no longer hides a migration from a status.
- The words of a state are fixed here and in the format, so a port must give the same ones.
