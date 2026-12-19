# 0008 The command-line tool and its commands

Accepted December 19, 2026.

## Context
The command-line tool is a full part of the project. It serves people who do not write Rust, and it is how most users meet the tool first. Its words must be readable without knowledge of any other migration tool, and one word must mean one thing.

## Decision
The commands are short verbs, with no aliases:
- `new "<name>"` creates the next numbered migration file.
- `up` applies everything pending. `up --to N` stops at version N.
- `down N` reverts N migrations. `down --to N` reverts back to version N, and `down --to 0` reverts everything. `down` with no argument is refused.
- `status` shows what is applied, pending and failed. `history` shows the ledger. `check` verifies the source without a target.
- `resolve` records a person's word on a statement whose outcome is unknown. `unlock` clears a stale lock.
- `rebuild` drops what the migrations created and applies everything again. It is refused unless the target is marked as disposable.
- The tool can also show a plan without running it, adopt a database that already holds the result of some migrations, and convert a folder written for another tool.

## Consequences
- The commands and `CONTEXT.md` use the same words.
- The flags, the output and the exit codes are specified with the format.
