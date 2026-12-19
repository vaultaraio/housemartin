# 0002 A written format, a core without input or output, and a conformance suite

Accepted December 19, 2026.

## Context
housemartin is meant to be usable from languages other than Rust. Another language can wrap the Rust code or implement the tool again. Either way, two implementations must agree on what a migration file means and on what the ledger holds, or one cannot work on a database that the other migrated.

## Decision
Four parts exist from the first commit of code:
- a written format, with a version number, for migration files and the ledger
- a core that does no input or output: it reads the source, orders it, computes checksums and produces the plan
- a conformance suite written as data: each case is a folder of files and the expected result
- a command-line tool whose output a program can read

## Consequences
- Every rule of the format is written in the format's document and has a conformance case before code relies on it.
- A change to the format is a versioned event, not a refactor.
- The command-line tool serves every language from the first release, before any port exists.
- Whether a port wraps the core or implements it again is chosen for each language.
