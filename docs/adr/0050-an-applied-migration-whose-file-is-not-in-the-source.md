# 0050 An applied migration whose file is not in the source

Accepted 22 December 2026.

## Context
Record 0006 lets a build revert a migration that it never held, and record 0023 speaks of a file that has left the source. No record said what `up` does when the ledger holds an applied migration and the source has no file for it. Two cases differ. A program that was rolled back to an older release has a source that ends below the target. A source that lost a file from its middle no longer describes the target.

## Decision
- A target is ahead of a source when it holds applied migrations that have no file there, and each of them has a version above the highest version in the source. With a source that holds no migration, every applied migration counts as above.
- `up` does not refuse a target for being ahead. A pending migration would be below the highest applied version, which record 0004 refuses, so `up` applies nothing. It says how many migrations the target holds that the source does not.
- `up` refuses when an applied migration has no file and its version is below the highest version in the source, as it refuses a changed file (record 0007). The person puts the file back, or reverts the migration.
- `down` needs no file and is refused in neither case. `status` shows such a migration with the name that the ledger holds.

## Consequences
- A program that runs `up` when it starts still starts after its release was rolled back.
- An `up` with an empty source changes nothing on a target that holds migrations, and says how many it holds.
- With counter numbering, record 0004 already refuses a source with a file missing from its middle. The refusal above is new only for timestamp numbering.
- The refusal has an error kind in the format (record 0027).
