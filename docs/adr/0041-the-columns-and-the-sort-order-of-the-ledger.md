# 0041 The columns and the sort order of the ledger

Accepted 22 December 2026.

## Context
The ledger is small, and one read of all of it in order of sequence number serves every command (record 0034). Its kinds of row will grow with the format. A port must be able to write and read each column with its own client.

## Decision
- A row holds: its sequence number, its time, its kind and the format version it was written under; the version and the name of the migration; the section, the position and the text of the statement; the checksum and the stored down; a person's answer; the error code and the message; how long the statement took, as the runner measured it; the database user, the build and the label.
- A column that a kind does not use holds the default of its type: 0, an empty string or an empty list. No column is `Nullable`.
- The kind and the section are strings, not an `Enum`.
- The stored down is a list of strings. An empty list means irreversible, because a down holds at least one statement.
- The server fills in the time and the database user, through column defaults.
- The table is sorted by the sequence number alone.
- The only checksum in the ledger is that of a migration (record 0017). The checksum that record 0023 puts beside a statement's text is read as this one: a statement has none of its own and is compared by its text.

## Consequences
- A new kind needs no change to the table on any target.
- A column with few values at the front of the sort order would let the index skip nothing in a table this small, and the one read that matters is already in order.
- `docs/format.md` gets the exact names and types with the code that writes them.
