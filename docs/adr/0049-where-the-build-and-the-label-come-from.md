# 0049 Where the build and the label come from

Accepted 22 December 2026.

## Context
Record 0022 puts the database user, the build and a label on each row, and reads nothing from the machine that runs the command. It does not say what the build is. Record 0009 lets a program with a built-in source offer the whole command set.

## Decision
- The build is a text that names the program that ran the command. For the standalone tool it is the tool's name and version. For a program with a built-in source it is that program's package name and version, taken when the program is compiled. A program may pass a text of its own in their place, for example one that holds a commit.
- The label is a text that the caller passes for one run. It is empty by default and stored as given.
- The server fills in the database user, through the column default `currentUser()` (checked on ClickHouse 27.1.1.785 on 22 December 2026).

## Consequences
- The tool reads no host name, no login and no environment. What a caller wants on record goes in the label.
- A program that passes no build still records which of its releases made a change.
- The name of the option that carries the label belongs with the commands.
