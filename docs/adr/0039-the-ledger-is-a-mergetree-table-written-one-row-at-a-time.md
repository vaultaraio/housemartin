# 0039 The ledger is a MergeTree table, written one row at a time

Accepted 22 December 2026.

## Context
A row must be stored before the statement it describes is sent, so a write to the ledger cannot wait for a batch, which is what ClickHouse's best-practice rules advise for inserts (rule `insert-batch-size` of its agent skills, read on 22 December 2026). Measured on 27.1.1.785 on 22 December 2026, on a local server: 5000 inserts of one row each, one after the other with `async_insert=0`, took 8.1 s with no error, and a count after every 100 inserts found at most 7 active parts. That server slows inserts at 1000 active parts and refuses them at 3000. With the default async inserts a write took about 40 times longer (measured on 21 December 2026). The `KeeperMap` engine is switched off by default (record 0016).

## Decision
The ledger's engine is `MergeTree`, with no partition key and no expiry. On a cluster it is the replicated form of the same table. Each row is one `INSERT`, sent with `async_insert=0`.

The format fixes the columns, the sort order and the meaning of each row. It does not fix the variant of the engine, which follows the kind of target.

## Consequences
- The ledger is kept for good, so it needs no partition to drop.
- A write is stored when the server answers, whatever the user's profile says about async inserts.
- How the database and the table are created on each kind of cluster, the quorum of a write, and a cluster with several shards are decided with tests on a cluster.
