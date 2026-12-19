# 0015 Supported versions follow upstream

Accepted December 19, 2026.

## Context
A tool that promises to work with a version must test against it. On December 19, 2026, the official `clickhouse` crate, 0.15.3, required Rust 1.89.0.

## Decision
- ClickHouse: housemartin supports the versions that ClickHouse itself supports at the time of each release. Each release is tested from the oldest of them to the newest.
- Rust: the minimum version is the one the official client requires.

## Consequences
- Both promises stay true without a judgment call.
- A rise in the minimum Rust version follows the client and is noted in the changelog.
- An older ClickHouse may work, and is not tested.
- The README lists the exact versions each release was tested against.
