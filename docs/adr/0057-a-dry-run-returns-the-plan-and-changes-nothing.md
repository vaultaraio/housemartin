# 0057 A dry run returns the plan of an up or of a down and changes nothing

Accepted 23 December 2026.

## Context
Record 0008 says that the tool can show a plan without running it. A status holds only the plan of an `up` of every pending migration (record 0054), not of `up --to N` or of a `down`, and it makes no parse check (record 0047), so it cannot say that the server would refuse a statement. A person wants to see both before anything changes.

## Decision
- A dry run takes the command of an `up` or of a `down` and returns the plan that the command would carry out, or the error that would end it before its first statement.
- Its steps, in order: the check that the server answers, the read of the ledger as a status makes it (record 0054), the plan, the parse check of every statement of the plan (records 0047 and 0051). It creates nothing, takes no lock, writes no row and sends no statement of a migration.
- It does not look at the lock: the plan is made from the source and the ledger, not from the lock, and a status shows the lock.
- It adds no request, no rule in the core and no error kind, and it returns no text.

## Consequences
- A lock that is held does not refuse a dry run, so the command itself can still be refused with `locked`.
- A dry run is a look that can be out of date: the command reads the ledger again under the lock and makes the plan and the parse check again. While a run is alive, a dry run can end with `statement-waiting-for-a-person` for a statement that is running.
- A dry run that succeeds does not promise that the command succeeds: the server parses a statement and does not run it (records 0047 and 0051 give the limits of the parse check), and a dry run does not check that the user has the rights that the command needs, for the ledger and the lock or for the statements. So the command can still end with `request-failed` or `statement-failed`.
- The database user needs only `SELECT` on the table `ledger`: the server parsed statements for a user with no grant (checked on ClickHouse 27.1.1.785 on 23 December 2026).
- How a plan is printed is decided with the command line.
