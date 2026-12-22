# 0042 The ledger is created on first use, and each row carries its format version

Accepted 22 December 2026.

## Context
A target that was never migrated has no ledger. The format has a version number (record 0002), and a later version may add kinds of row or columns. An older tool that reads such a ledger must not guess what a row means.

## Decision
- The first command that changes a target creates the ledger's database if it is missing, takes the lock, and creates the table named `ledger` if it is missing. There is no command to set a target up.
- A command that only reads creates nothing. On a target with no ledger it reports that nothing is applied.
- Each row holds the format version of the source it was written for.
- A reader refuses a ledger that holds a row with a format version or a kind that it does not know.

## Consequences
- The first `up` on a new target needs no step before it. The account needs the right to create the database, or a person creates it first (record 0013).
- A ledger can hold rows of several format versions, and each is read by the rules of its own.
- How a later format changes the table is decided when there is one.
