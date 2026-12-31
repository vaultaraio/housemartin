# 0077 A failed statement can be resolved where it failed

Accepted 31 December 2026. Supersedes the part of record 0075 that sends every error to status for the resolve commands, for a statement that the server answered.

## Context
On ClickHouse 27.1.1.785 on 30 December 2026, a misspelled table name (code 60) gave a message of 462 characters whose last 108 were the server's answer, and a hint to `status`. A person typed four commands to get past it: `up`, `status`, the pasted `resolve` and `up`.
Record 0010 names two kinds of failure. With no answer, nothing says whether the statement started, ended or still runs. With an answer, a person has the server's own text to judge by. An answer does not prove that the work ended: a mutation that was answered with code 341 stays unfinished in `system.mutations` (ClickHouse 27.1.1.785, 30 December 2026, [a test](../../crates/housemartin/tests/integration/run/failure.rs)).

## Decision
- The message of `statement-failed` names the statement, then gives what the request gave. With no answer it says that the statement may still be running.
- After the `unknown` row of a failed statement, a run reads the UUID of the ledger's table once, and the error holds the ledger revision that ends with that row.
- When the server answered with an error code other than 0 and the error holds a revision, the hint of `up` and `down` gives both `resolve` commands, as record 0065 first had it, each with that revision.
- The hint and `status` print the `--not-run` command first, because it is the likelier one after an error that the server answered.

## Consequences
- The protection of record 0075 holds, because any row after the outcome row gives `ledger-changed`. Record 0046 stands: every failed statement is unknown, and nothing is sent again without a person's word.
- `status` prints the same two commands as before, in the new order. A lost reply, a run with no revision and every other error keep the hint to `status`.
- `up` and `down` ask nothing after a failure, so a run with nobody there ends with status 1.
- Checked on ClickHouse 27.1.1.785 on 31 December 2026 in the [command line tests](../../crates/housemartin/tests/integration/command_line/hint/failed_statement.rs).
