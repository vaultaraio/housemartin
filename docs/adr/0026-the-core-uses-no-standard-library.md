# 0026 The core is built without the standard library

Accepted 19 December 2026.

## Context
Record 0002 says the core does no input or output. A rule that only a review enforces is broken sooner or later, by a new call or by a new dependency. The same code must run inside a procedural macro at compile time, inside the runner, and wrapped for another language.

## Decision
`housemartin-core` is a `no_std` crate. It uses the allocator and nothing else of the standard library, and it forbids unsafe code. A permanent test checks what the compiler cannot see: every package in the core's run-time dependency tree is on a reviewed list, and none has its `std` feature on.

## Consequences
- The compiler refuses a use of files, the network, the environment or a clock in the core's own code.
- A dependency joins the list only after a person has checked that it is pure computation.
- The core runs wherever an allocator exists.
- A crate that needs the standard library cannot be used in the core.
