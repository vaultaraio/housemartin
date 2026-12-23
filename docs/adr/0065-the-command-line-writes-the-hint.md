# 0065 The command line writes the hint

Accepted 23 December 2026. Supersedes the part of record 0063 that says that the resolution stays for the person to type.

## Context
An error that names a statement gives three values, and `locked` gives four, and a person had to make the command from them. The library cannot write that command, because it does not know the name of the program or the options that were typed.

## Decision
- The command line, not the library, writes a hint after the error line. The messages and kinds of the library do not change.
- An error that names a statement a person must resolve gets both `resolve` commands, and neither is a default.
- `statement-not-parsed` after a `down` gets `resolve` with `--ran`. A held lock gets `unlock --since`, and `folder-not-read` gets `new`.
- A command repeats the options as typed, and never the password that was typed at the terminal or a value of a variable. The address that it repeats is one that the command line accepted (record 0060), and `new` carries none.
- The hint is for people and is not part of the format. `status` shows it in its text and not in its JSON.

## Consequences
- A person can copy a command and run it. The person still chooses the resolution, after a check of the target.
- `unlock-not-recorded` gets no hint, because its lock is already cleared.
- A value is quoted for a POSIX shell on every system.
