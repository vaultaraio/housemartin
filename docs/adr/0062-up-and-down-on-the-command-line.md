# 0062 Up and down on the command line

Accepted 23 December 2026.

## Context
An `up` and a `down` change a target, and a `down` can destroy data. Record 0014 asks a protected target to show its plan and to need an explicit confirmation, and the mark that makes a target disposable is not built yet. A script has no person to answer a question. A dry run returns a plan (record 0057), and the label of a run needs an option (record 0049).

## Decision
- `up` and `down` each take `--dry-run`, which prints the plan with its statements, and `--label <text>`.
- `down` makes a dry run and prints the plan. When the plan holds a migration and `--dry-run` was not given, it asks before it reverts. Only the whole word `yes` goes on, because a single letter is typed by habit.
- `--yes` goes on with no question, for a script. Without it, when standard input is not a terminal, a `down` that would ask is refused: a command that waits for an answer that cannot come would hang, or would read a pipe as the answer.
- Every target counts as protected, because the mark of record 0014 is not built.
- The printed text is for people and is not part of the format, so that it can improve, as the text of `status` can (record 0061).

## Consequences
- A script must give `--yes` to revert.
- The plan that `down` shows can be out of date when the run starts (record 0057), and the run makes its own plan under the lock.
- The step that asks can serve another command that changes a target.
