# 0021 Test floors and mutation tests on every change

Accepted 19 December 2026.

## Context
A migration tool runs SQL against production databases, so a bug that slips past its tests can damage data. Line coverage shows which lines ran during the tests. It does not show whether a test would notice if a line were wrong. Mutation testing does: it changes the code on purpose and expects a test to fail.

## Decision
- Line coverage must be 100% in `housemartin-core` and at least 99% across the workspace, measured with a real ClickHouse server.
- Every pull request runs mutation tests on the lines it changes. A mutant that no test catches fails the check.
- A pull request does not run mutation tests over the whole repository.

## Consequences
- The core has no input or output, so a conformance case can reach every line of it.
- A line that cannot be tested is excluded by name, with a written reason. It is never left to pull the number down.
- A mutant that cannot be caught is skipped by name, with a written reason.
- The mutation check is enforced from this record on. The coverage floors are enforced from the first feature, because the placeholder crates have nothing to measure.
- Mutation tests on a change do not show whether older code is well tested. A run over the whole repository is a separate step.
