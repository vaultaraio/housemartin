# 0007 A reverted migration's file may be edited

Accepted December 19, 2026.

## Context
An applied migration must never change, or two targets could hold different schemas under one version. During development the common loop is down, edit, up. Record 0006 makes a reverted migration pending again.

## Decision
A reverted migration is pending, and a pending file may be edited. No flag is needed.

## Consequences
- The rule "an applied file is never edited" holds for as long as the migration is applied.
- The ledger keeps every event: the first apply with its checksum, the revert, and the next apply with the new checksum.
- The checksum check compares the source with the latest apply that was not reverted.
- Two targets can hold different text for one version, when one was reverted and the file edited and the other was not. The second target refuses the edited file until the migration is reverted there too.
