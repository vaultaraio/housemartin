# 0053 The caller of the runner can name the ledger's database

Accepted 23 December 2026.

## Context
The name of the ledger's database comes from the setting `ledger_database` of the source (records 0013 and 0019), so every run of one source on one server shares one ledger and one lock. A program that reads its source from a folder then cannot run its tests side by side on one server, unless it writes a settings file for each test. Record 0028 keeps a caller from getting another database without a message.

## Decision
- The runner takes the name of the ledger's database as an option. A runner that is given one uses it in place of the setting, in every command and for everything that a run names by it: the database, the ledger, the lock, the query id of a statement and the database that an error holds.
- The name follows the rule of the setting, and the core holds that rule alone. The runner checks the name when it is given, before any request, and refuses a bad one with the kind `bad-ledger-database`, the kind of the same fault in the settings file (record 0027).
- Without the option nothing changes: the setting, or its default, names the database.

## Consequences
- Tests run side by side on one server, each with a ledger and a lock of its own, and one source serves targets that each keep their ledger under a name of their own.
- A ledger of its own is a lock of its own. Two runs with different ledger databases do not see each other's lock or each other's rows, so two such runs that change the same tables are not kept apart, and neither knows what the other applied. A run with another name than an earlier run on the same data finds an empty ledger (record 0013). The option is for runs that work on different data.
- The caller gives the name in its own code, so no run gets another database without asking for it (record 0028).
- This record adds no flag to the command line and no environment variable.
