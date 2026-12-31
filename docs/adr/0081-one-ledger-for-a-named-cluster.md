# 0081 One ledger for a named cluster

Accepted 31 December 2026.

## Context
A command sent to one server of a cluster made its ledger and lock there alone, and a run through another server applied migrations again. A ledger path with no shard gives every server every row (record 0080). ClickHouse 27.1.1.785, 31 December 2026: `ON CLUSTER` refusals arrived as successes in 2 of 20 sends without `wait_end_of_query=1`; a `CREATE ... ON CLUSTER` whose replica name was the same on every server failed with code 253 and left the table on one server of three, and a macro that a cluster numbers again in each shard gives two servers one name.

## Decision
- One option, `--cluster`. The ledger's database, table and lock are made `ON CLUSTER`, the ledger replicated, and every row is written with a quorum of every server, all of which a run needs alive. A statement that says `ON CLUSTER` is waited for with no limit (`distributed_ddl_task_timeout=-1`).
- The replica name is `'{server_uuid}'`, so no server needs a macro (three active replicas on 27.1.1.785 and on 26.11.20.21, 31 December 2026).
- Without a name, a command is refused on a server that has a keeper and is part of a cluster with other servers. The stock configuration of 22.8.21.38 holds sample clusters of two or more rows and no keeper (read in its source on 31 December 2026, not measured), and such a server runs as one server.

## Consequences
- On a cluster the constraint of record 0071 is stored with the name as text and guards nothing (27.1.1.785, 31 December 2026). The runner's check of the binding is the guard.
- Known limits, not measured: servers cloned from one disk image share the ID, and a server rebuilt from empty disks is a new replica whose old name stays in the keeper until a person drops it. Measured (27.1.1.785, 31 December 2026): the ledger table of a server added later has a UUID of its own, so a revision read through it is refused through another server.
