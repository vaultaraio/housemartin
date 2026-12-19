# 0005 No template language

Accepted December 19, 2026.

## Context
A template language lets one migration render differently for each environment. It also adds a large surface. Every implementation would need an engine that renders identically, and the checksum would have to cover either the template or the rendered SQL, each with a gap of its own.

## Decision
housemartin has no template language. The SQL in a migration is the SQL that runs.

## Consequences
- The checksum covers exactly what runs.
- A value may still have to differ between targets, a cluster name for example. If tests on clusters show that it must, the answer is plain named variables, with no loops and no conditions.
- A team that generates migrations with template logic can render the files with its own tool before housemartin reads them.
