# 0028 The settings file is one of the files of a source

Accepted 19 December 2026.

## Context
Record 0019 keeps a source's settings in `housemartin.toml`. An implementation could take the settings as an input apart from the migration files. Then every caller must find the file itself, and a caller that forgets gets the defaults without a message. With a ledger database other than the default, such a run reads the wrong database, sees an empty history, and could apply every migration again.

## Decision
An implementation is given every file of the source by name, and it finds the settings itself: the file named exactly `housemartin.toml`. With no such file, the source gets the defaults.

## Consequences
- No caller can forget the settings.
- The conformance suite tests that a port finds and reads the file.
- The standalone tool, the compile-time macro and a port all hand over the same input.
