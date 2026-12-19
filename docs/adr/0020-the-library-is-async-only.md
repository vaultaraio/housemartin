# 0020 The library is async only

Accepted December 19, 2026.

## Context
The official `clickhouse` crate is asynchronous, built on tokio and hyper (checked for version 0.15.3). A blocking form of every function would double the surface to document, test and keep in step.

## Decision
The library's functions are async. There is no blocking form.

## Consequences
- The command function of record 0009 starts its own runtime, so a program whose `main` is not async still gets the whole command set.
- A blocking form can be added later without breaking anything.
- The core is neither async nor blocking. It does no input or output (record 0002).
