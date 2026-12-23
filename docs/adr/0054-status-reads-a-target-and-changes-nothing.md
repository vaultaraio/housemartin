# 0054 Status reads a target and changes nothing

Accepted 23 December 2026.

## Context
Records 0008, 0013, 0016 and 0050 say what `status` shows, and record 0042 says that a command that only reads creates nothing. A person looks before an `up`, after `locked` and when a statement waits, so the look must work while the lock is held. A user who may not read the ledger or see the lock must not be told that nothing is applied or that no lock is held.

## Decision
- A status only reads, in this order: the check that the server answers, the lock, the ledger. It returns the name of the ledger's database, the holder of the lock, the state of the ledger and the plan of an up or its error, and no text. The error of the plan is part of the status.
- The ledger is read from its table directly, and the table `lock` is read itself when its comment is not seen. Only the answers "no such database" and "no such table" read as "not there" (checked on ClickHouse 27.1.1.785 on 23 December 2026: codes 81 and 60, and code 497 for a user with no `SELECT` on the table). No new rule in the core, no new error kind.

## Consequences
- A status needs `SELECT` on the tables `ledger` and `lock`, or on the ledger's database. A server that answered "no such table" for a table that its user may not read would make a status say that there is no lock, or that nothing is applied.
- A status is a look that can be out of date. `resolve` takes the lock and reads the ledger again, and `unlock` compares the four values, but `resolve` accepts a statement whose state changed since the look, so a person looks again and checks the target before a `resolve`.
- The plan in a status does not say that an `up` would run: an `up` is still refused while the lock is held, and it still makes the parse check. When the plan is refused, the status holds its first problem and no plan, so it lists neither the pending migrations that have no row in the ledger nor what the plan calls ahead.
- A listing of every migration with its state, one that never fails, would be a rule of the core. This record does not decide it.
- How a status is printed is decided with the command line.
