# 0083 The mark of a disposable target is a row of the ledger

Accepted 2 January 2027.

## Context
Record 0014 protects every target unless a person marks it as disposable, and leaves open how the mark is stored, set and removed. Record 0040 says that both acts are rows of the ledger about the target.

## Decision
- The mark is two kinds of row of format version 1, `disposable` and `protected`, each with version 0. The latest of them counts. A ledger with neither is protected.
- `mark disposable` and `mark protected` set it, under the lock, and create the ledger when there is none. A mark that is already there writes no row.
- `mark disposable` asks on every target, and `--yes` skips the question. `mark protected` asks nothing.
- On a disposable target `down` shows its plan and asks no question. `adopt` asks on every target.

## Consequences
- `down` reads the mark in the ledger of the target that it is sent to. So a `down` without `--yes` that is sent to a wrong address asks there, unless that target is marked too. `mark disposable --yes` sent to a wrong address does mark that target.
- `down` reads the mark after it prepared the down, so a mark that changes in between ends it with `down-changed`.
- This replaces the line of record 0062 "Every target counts as protected, because the mark of record 0014 is not built".
