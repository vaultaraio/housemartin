# 0025 A failure is unknown unless it is proven refused

Accepted 19 December 2026.

## Context
Record 0010 retries a refused statement and stops for a person when the outcome is unknown. An error answer from the server does not always mean that nothing happened. Tested on ClickHouse 26.11: a cluster-wide statement with one server down answered HTTP 200 with error code 159 inside the body, after the live server had applied it. An INSERT is written in blocks, so one that fails partway can leave earlier blocks in place.

## Decision
A failure counts as refused only when its error code is on a written list of codes that mean the statement never started, such as a syntax error, a missing table or a name that already exists. Every other failure is unknown.

## Consequences
- The list is part of the format. Each entry is backed by a real answer captured from a server and kept in the conformance suite.
- The list starts short and grows as evidence is added. Until then, more failures wait for a person.
- A statement that may have run in part is never sent again without a person's word.
- An answer with HTTP status 200 is not proof of success. The runner reads the body for an error.
