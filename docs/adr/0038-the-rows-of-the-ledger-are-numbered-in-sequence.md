# 0038 The rows of the ledger are numbered in sequence

Accepted 22 December 2026.

## Context
The state of a statement and of a migration is its latest row (records 0035 and 0036), so the order of the rows must be exact. On a cluster two servers have two clocks, and two rows of the ledger can be less than 2 ms apart (measured on 27.1.1.785 on 22 December 2026: 1.6 ms for each write). The clock of the machine that runs the command differs from one machine to the next, and record 0022 reads nothing from that machine.

## Decision
Each row carries a sequence number. The first row has 1, and each later row has 1 more than the row before it. A run learns the last number when it reads the ledger, after it takes the lock. Every command that writes to the ledger takes the lock first, `resolve` included.

A reader that finds a repeated number or a gap refuses the ledger. Each row also carries the time of the server's clock when it was written. The time is for people, and no rule uses it.

## Consequences
- Only the holder of the lock writes, so the order needs no clock.
- If a person clears the lock of a run that is still alive, both runs write the same number, and the next reader sees it.
- A gap shows that a row was deleted.
- After a repeat or a gap, a person repairs the ledger with SQL before any command runs again.
