# 0001 Rust, on the official ClickHouse client

Accepted December 19, 2026.

## Context
A migration tool needs a way to talk to ClickHouse. ClickHouse publishes an official Rust client, the `clickhouse` crate. A program that uses it already has that client in its build. A migration tool that brings a second client adds a second connection stack to that program.

## Decision
housemartin is written in Rust. Its runner talks to ClickHouse through the official `clickhouse` crate and no other client.

## Consequences
- A program that already uses the official client hands its own client to housemartin.
- The official client speaks HTTP, and ClickHouse runs one statement in each HTTP request. housemartin splits a migration into statements itself. See record 0003.
- housemartin follows the official client's releases. A breaking release there is work here.
- The core must not depend on the client. See record 0002.
