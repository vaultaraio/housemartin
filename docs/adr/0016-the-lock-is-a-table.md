# 0016 The lock is a table, cleared only by a person

Accepted December 19, 2026.

## Context
Two runs must never migrate one target at the same time. Creating a table that already exists fails, and the server decides the winner. Tested on ClickHouse 27.1 and 26.11: of 30 requests at once on one server, exactly one created the table. On a two-server cluster with one runner on each server, exactly one won in every round, both through `ON CLUSTER` and in a `Replicated` database. A table local to one server did not lock the cluster. The `KeeperMap` engine is switched off in a single server's default configuration.

## Decision
housemartin takes the lock by creating a table named `lock` in its own database, with no `IF NOT EXISTS`, and releases it by dropping the table. The table's comment says who holds the lock, since when and with which build. A lock never expires by time. A person clears a stale one with `unlock`.

## Consequences
- One method serves a single server and both kinds of cluster. On a cluster the table is created cluster-wide.
- A slow statement never has its lock taken from under it.
- A crashed run leaves the lock in place. `status` shows the holder, and `unlock` records who cleared it.
