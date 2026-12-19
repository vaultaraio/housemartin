# 0018 Marker lines are SQL comments that carry the tool's name

Accepted December 19, 2026.

## Context
Record 0006 puts the up and the down of a migration in one file. Something must separate them, and something must say that a migration is irreversible. The file should stay plain SQL that any editor, formatter or linter accepts.

## Decision
- The up SQL comes first and needs no marker.
- A line `-- housemartin:down` starts the down SQL.
- A line `-- housemartin:irreversible` says the migration has no down.

## Consequences
- A migration file is valid SQL with comments.
- The tool's name makes a marker unmistakable and easy to search for.
- `new` writes the marker, so nobody types it.
- The exact rules are part of the format: where a marker may stand, and what happens when both markers or neither appear.
