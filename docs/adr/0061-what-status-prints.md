# 0061 What status prints

Accepted 23 December 2026.

## Context
A person reads a status before an `up`, and a script reads it to decide what to do. One text cannot serve both and stay free to improve.

## Decision
- `status` prints text for people, which is not part of the format and may change.
- With `--json` it prints one JSON object with every fact of the text. Its keys and fixed words are part of the format, and a reader ignores a key that it does not know.
- Both are made from one report, so they cannot disagree.
- The exit status is 0 whenever the status was read, also when an `up` would be refused. It is 1 only when the status could not be read or printed.

## Consequences
- A script reads `up` and `lock` from the JSON instead of parsing the text or the exit status.
- A new fact can be added as a new key without breaking a reader.
