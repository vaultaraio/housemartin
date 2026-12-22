# 0035 A statement leaves a row before it is sent and a row for its outcome

Accepted 22 December 2026.

## Context
Record 0010 tells a refused statement from an unknown one, and record 0025 gives the rule that separates them. If each reader applied that rule to a stored error code, two versions of the tool, or the tool and a port, could read one ledger in two ways: one would retry what the other holds for a person.

## Decision
A statement leaves these rows:
- `started`, written before the statement is sent, with its full text.
- Then one of `finished`, `refused` or `unknown`, written by the runner that saw the answer. `refused` and `unknown` hold the server's error code and message. `unknown` is also written for a lost connection.
- `resolved`, when a person says whether the statement ran.

The state of a statement is its latest row. `finished`, or resolved as ran: done. `refused`, or resolved as not run: the next run sends it again. `unknown`, or `started` with nothing after it: the run stops for a person.

## Consequences
- The verdict is stored, so every reader agrees. The code and the message beside it let a person check it.
- When the refused list grows, an older `unknown` row stays unknown.
- Unknown means that nothing proves the statement did not run. An answer may be on record.
