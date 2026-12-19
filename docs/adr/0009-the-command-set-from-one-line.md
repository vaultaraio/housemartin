# 0009 A program with a built-in source gets the command set from one line

Accepted December 19, 2026.

## Context
A Rust program can build its migrations into its own binary. It then needs commands to apply and inspect them. If each program writes its own command line around library functions, every user builds the same commands again, each a little differently.

## Decision
The library offers the command-line tool as a function. A program that builds its source in calls that function from `main` and has the same commands as the standalone `housemartin` binary. The standalone binary is the same code, reading its source from a folder.

## Consequences
- The two cannot drift apart, because they are one implementation.
- The command-line parser is an optional part of the library. A program that only calls the library's functions does not compile it.
- The build recorded in the ledger is that of the program that calls the function.
- `new` writes a file, so it needs the folder. Which commands work with a built-in source is specified with the commands.
