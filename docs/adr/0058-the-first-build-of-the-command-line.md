# 0058 The first build of the command line

Accepted 23 December 2026.

## Context
Record 0008 names the commands of the command-line tool and leaves their flags, output and exit codes to be specified with the format. Some of its commands rest on rules that the format does not have yet.

## Decision
- The first build holds `up` and `down`, each also as a dry run, `status`, `resolve`, `unlock`, `check` and `new`. `history`, `rebuild`, adopting a target and converting a folder come later.
- The standalone tool reads the source from the folder that `--source` names, by default `migrations` in the folder that the tool runs in, so a project that keeps its files there needs no option.
- A result is plain text on standard output, with no table drawing and no color of the tool's own, so it reads the same in a terminal, in a log and in a script.
- An error is `error (<kind>): <message>` on standard error, so a person reads the message and a program reads the kind (record 0027).
- The exit status is 0 when the command did what was asked, 1 when it was refused or failed and 2 when it was typed wrong.
- The first build shows no progress for each statement. A person watches a long run with `status` from a second terminal, which works while the lock is held (record 0054).

## Consequences
- `check` and `new` need no server, so they are built first and the other commands follow into the same frame.
- A script tells a refusal from a typing mistake by the status.
- The format document holds the commands, the options, the output and the statuses.
