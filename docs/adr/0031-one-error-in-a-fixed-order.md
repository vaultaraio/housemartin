# 0031 A source gives one error, the first in a fixed order

Accepted 19 December 2026.

## Context
A source can have several problems at once. If each implementation reported whichever problem it met first, the same source would be refused for different reasons by different implementations, and the conformance suite could not say which answer is right.

## Decision
Reading a source reports one error: the first in a fixed order of checks, which the format document states. The settings come first, then the file names in ascending byte order, then duplicate versions, then gaps.

## Consequences
- The same source gives the same error in every implementation, and a conformance case can pin it.
- The order of checks is part of the format. Cases whose names start with `order-` hold it in place.
- A user with several problems fixes them one at a time.
