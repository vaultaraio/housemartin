# 0080 A cluster of three servers for the tests

Accepted 31 December 2026.

## Context
A run on a named cluster needs tests on a real one. On ClickHouse 26.11.20.21, three servers in two shards (25, 26, 30 and 31 December 2026): a replicated table whose path names no shard had three replicas, a row written with a quorum of 3 was read on the other two, `clusterAllReplicas` failed with 279 for a host that did not answer, and `SYSTEM STOP FETCHES` on one table made a quorum write fail with 319 and then 286.

## Decision
- `just cluster-start` starts three processes of the program that serves the one server: two replicas of shard 1, shard 2, and the keeper inside the first. A second cluster name adds an address where nothing listens. The `justfile` holds the variables and their defaults.
- No test stops or starts a server. A test makes a server fall behind with `SYSTEM STOP FETCHES` on a table of its own.

## Consequences
- `just test-all` and `just ci` need the cluster, and `just check` does not.
- On 27.1.1.785 (31 December 2026): `total_replicas` was 3, the query named the address with 279, the quorum write ended with 319 after a wait of 2000 ms and its repeat with 286, and after `SYSTEM START FETCHES` the repeat succeeded with one row on each server.
