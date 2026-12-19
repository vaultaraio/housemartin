# 0014 A target is protected unless it is marked disposable

Accepted December 19, 2026.

## Context
`down` and `rebuild` can destroy data. A confirmation flag on the command line guards against a slip of the hand. It does not guard against a script that carries the flag and is pointed at the wrong address.

## Decision
Every target is protected by default. A person can mark a target as disposable, and the mark is stored in the target itself.
- On a protected target, `rebuild` is always refused, and `down` shows its plan and needs an explicit confirmation.
- On a disposable target, both run without a prompt.

## Consequences
- A wrong address cannot make a production target disposable.
- A development or test target is marked once, and the loop of down, edit, up stays short.
- How the mark is stored, set and removed is part of the format.
