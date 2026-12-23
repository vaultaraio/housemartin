# 0063 How resolve is typed

Accepted 23 December 2026.

## Context
Record 0008 gives the command line a `resolve`, and record 0058 puts it in the first build. The library names a statement by three values, and the errors for a statement that failed or that waits for a person give them as version, section and position. A wrong resolution makes the next `up` or `down` leave out a statement that never ran, or send one a second time.

## Decision
- A statement is named by three options, and all three are needed: `--migration <version>`, `--section <up|down>` and `--statement <position>`. The help calls the three values version, section and position, as those errors do, so a person copies them from the error.
- The option for the version is `--migration`, because the parser gives `--version` to the build of the program (record 0049), and one word must mean one thing (record 0008).
- The resolution is one of two flags, `--ran` or `--not-run`, and exactly one must be typed. There is no default, because neither resolution is safe to assume.
- `--label <text>` gives the label of the run (record 0049).
- The command only records. It sends no statement of a migration, and it cannot check what a person says.

## Consequences
- A `resolve` with neither flag, with both, or without one of the three options is wrong usage, and no request is sent.
- A person who wants a statement sent again corrects what made it fail, in the file or on the target, resolves the statement as not run and runs `up` or `down`.
- The error for a statement that failed or that waits for a person holds the three values that name it, so a later hint can fill in those three options. The resolution stays for the person to type.
