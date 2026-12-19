# 0019 A source keeps its settings in `housemartin.toml`

Accepted December 19, 2026.

## Context
A source has settings of its own: the format version, counter or timestamp numbering (record 0004), the one-statement rule (record 0003) and the name of the ledger's database (record 0013). The standalone tool reads a source at run time, and the macro reads it at compile time. If each takes its settings separately, the two can apply different rules to one folder.

## Decision
A source may hold a file named `housemartin.toml` beside its migrations. The standalone tool and the macro both read it. A source with no file gets the defaults: counters, no gaps, and a ledger database named `housemartin`.

## Consequences
- The same rules apply at build time and at run time.
- The settings travel with the migrations in version control.
- The file's keys are part of the format.
- The settings of a target, such as its address and its credentials, do not belong in this file.
