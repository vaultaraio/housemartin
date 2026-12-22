# 0034 The ledger is one append-only table of events

Accepted 22 December 2026.

## Context
ClickHouse has no transactions for schema changes (checked on 27.1.1.785: `BEGIN TRANSACTION` gives code 48), and `ALTER TABLE ... UPDATE` changes a row through a mutation, which writes the whole data part again (checked on the same version on 22 December 2026). Record 0010 needs an attempt on record before its statement is sent, and record 0007 needs every event kept. A second table for the current state could disagree with the log after a crash between the two writes.

## Decision
The ledger is one table. Each row is one event, and no row is ever updated or deleted. Whether a migration is applied, pending or failed is not stored: the core works it out by reading the rows in order.

## Consequences
- A crash needs no special case. A statement that started and has no outcome on record is the unknown case of record 0010.
- Working out the state is a rule of the format with no input or output. A conformance case for it is a source, a ledger as data and the expected plan.
- Every command reads the whole ledger. Measured on 27.1.1.785 on 22 December 2026, on a local server: 5000 rows read in order in 1 to 3 ms.
- The format lists the kinds of row. Records 0035, 0036 and 0040 name them.
