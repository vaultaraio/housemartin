# 0027 Every error has a stable kind name

Accepted 19 December 2026.

## Context
Two implementations of the format must refuse the same source for the same reason, and a program that runs the tool must be able to tell errors apart. The text of a message is written for people and has to stay free to improve.

## Decision
Each error of the format has a kind: a short name in lowercase words joined with hyphens, such as `duplicate-version`. The kind and its details are part of the format. The text of the message is not.

## Consequences
- The format document lists every kind with its details, and each kind has at least one conformance case.
- A conformance case expects an error by its kind and its details, never by its text.
- Renaming or removing a kind is a change to the format.
- A message can be reworded at any time.
