# 0004 A version is a whole number, with counter rules by default

Accepted December 19, 2026.

## Context
Some teams number migrations with a counter: 0001, 0002. Others use a timestamp, which never collides between branches. With a counter, two branches that add the same number collide when the source is built, where the mistake is cheap. With a timestamp, the same conflict shows only when a target meets the older file.

## Decision
A version is a positive whole number, and migrations are ordered by its value. Both `0007` and `20261219143000` are versions. By default versions start at 1, a gap is refused, and a pending migration below the highest applied version is refused. A source that declares timestamp numbering drops the gap rule and nothing else.

## Consequences
- Out-of-order refusal holds for both styles.
- Leading zeros do not change a version. `0007` and `7` in one source are a duplicate.
- How a source declares its numbering is part of the format.
