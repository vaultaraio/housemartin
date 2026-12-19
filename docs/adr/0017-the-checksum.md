# 0017 The checksum is SHA-256 of the text with line endings made equal

Accepted December 19, 2026.

## Context
The checksum decides when the tool says that an applied migration was changed. Version control and operating systems change line endings without anyone asking. Every other change to a file is made by a person, or by a tool acting for one.

## Decision
The checksum is the SHA-256 of the migration file read as UTF-8, after a byte-order mark is dropped and every `CRLF` or lone `CR` becomes `LF`. Nothing else is changed before hashing.

## Consequences
- A checkout with converted line endings raises no false alarm.
- Any other change counts, including one space or one comment.
- A file that is not valid UTF-8 is an error.
- The rule is short enough to be identical in every implementation. The conformance suite holds files with each kind of line ending.
