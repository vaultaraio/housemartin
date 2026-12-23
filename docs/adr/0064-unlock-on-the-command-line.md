# 0064 Unlock on the command line

Accepted 23 December 2026.

## Context
A run that dies leaves its lock, and the library's `unlock` must be given the four values of the lock that it clears (record 0016, record 0040). Two of the four can hold any text, so a person cannot be asked to type them. Clearing the lock of a live run can leave a ledger that every later run refuses, so the command must be hard to run by mistake, and a script has no person to answer a question (record 0062).

## Decision
- `unlock` first takes a status (record 0054), which changes nothing, and prints the lock that it found, with its four values and the warning to make sure that no run is alive. With no lock it ends with `not-locked`.
- Then a person agrees: with the answer `yes` to the question of record 0062, or with `--since "<time>"`, which names the lock by its time, with or without the ` UTC` that every text shows after it, and asks nothing. A time other than the lock's ends the command with `since-differs`, and nothing is changed.
- The time is enough to name the lock here, because the command compares it with the lock that it has just read: the time, the server's clock to the millisecond, tells that lock from one that a later run took, and one value can be copied from an error where four cannot. The command gives the library all four values that it read, and the library still compares all four.
- There is no `--yes`. An option that clears whatever lock is there would clear the lock of a run that started after the person looked. The lock is named, or a person answers.
- `--label <text>` gives the label of the run (record 0049).

## Consequences
- The library compares the four values again just before the takeover, so a lock that changed before that comparison is refused, with `lock-differs`, or with `not-locked` when it is gone. The known limit of the takeover remains.
- `--since` is for a script that a person starts: the person makes sure that no run is alive and gives the script the time from the error `locked` or from `status`. A program must not read the time and pass it on by itself.
- The command reads the ledger before it shows the lock. A ledger that the checks refuse ends it with that kind and the lock stays, where the library's `unlock` clears the lock and writes no row.
- The two errors of the step that asks name the option of their command: `--yes` for `down`, `--since` for `unlock`.
