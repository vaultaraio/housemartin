# 0060 How the command line is told its server

Accepted 23 December 2026.

## Context
The commands that need a server must be told which one, and a password that is typed as a flag stays in the history of a shell. `clickhouse` 0.15.3 has no TLS unless a feature asks, and its default client panics when the system gives no root certificate that can be used.

## Decision
- `--url` (`HOUSEMARTIN_URL`, else `http://localhost:8123`), `--user` (`HOUSEMARTIN_USER`) and `--database` (`HOUSEMARTIN_DATABASE`). A flag wins over its variable. An address with credentials or with a scheme other than `http://` and `https://` is refused.
- The password is `HOUSEMARTIN_PASSWORD`, or with `--ask-password` a hidden question on the terminal (`rpassword`: the standard library cannot turn the echo off without `unsafe`).
- The feature `cli` brings `rustls-tls-aws-lc` and `rustls-tls-native-roots`. Not `rustls-tls`, because the license of `webpki-roots` is not on the list in `deny.toml`.
- For `https://` the command line first loads the system's root certificates and ends with `no-root-certificates` when none can be used. For `http://` it makes a plain client that reads none.
- A file of named targets and an option for a certificate file are not part of this.

## Consequences
- The loader reads `SSL_CERT_FILE` and `SSL_CERT_DIR` in place of the system's store (`rustls-native-certs` 0.8.5, read on 23 December 2026).
- A program that turns `cli` on has a `Client::default()` that panics with no usable root certificate, also for `http://`.
- The build needs a C compiler.
- No test covers a run over HTTPS that succeeds, because the test server has no certificate. A test covers the failure against a server that speaks plain HTTP. One `status` that succeeded was made by hand on 23 December 2026, on macOS 27.2.1 with ClickHouse 27.1.1.785, `clickhouse` 0.15.3, `rustls` 0.23.49 and `rustls-native-certs` 0.8.5: `SSL_CERT_FILE` named the certificate of the throwaway authority that had signed the server's.
