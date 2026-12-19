# 0012 Every server must be alive before a run starts

Accepted December 19, 2026.

## Context
Tested on a two-server cluster, ClickHouse 26.11, with one server stopped. A write that needs every replica was refused. A cluster-wide CREATE answered "not finished on 1 of 2 hosts" while the live server had already applied it, and the stopped server caught up after it returned. Under record 0010 each such statement is unknown, and a person would have to resolve every one.

## Decision
Before anything runs, `up` and `down` check that every server the run needs is alive. If one is not, the run is refused with a message that names it.

## Consequences
- A migration is not possible while a cluster is degraded. The cluster is repaired first.
- The ledger can be written with a full quorum, so every replica holds every record.
- An override for emergencies can be added later without a change to the format.
