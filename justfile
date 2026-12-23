# The everyday commands of this repository. Run `just` to list them.
#
# `just check` needs a Rust toolchain, with the C compiler that it needs to link, just and pre-commit.
# `just ci` adds the checks that need more tools and a ClickHouse server. CI installs those tools, starts a
# server and then runs `just ci`.

# A test that needs a ClickHouse server is marked `#[ignore]`, so `cargo test` leaves it out and says so, and
# `just check` needs no server. This flag makes a test run include those tests. It is the one place that holds
# that choice: each recipe below that runs those tests passes it on.
server_tests := "--include-ignored"

# List the recipes.
default:
    @just --list --unsorted

# Install the git hooks. Run this once after you clone.
setup:
    pre-commit install --hook-type pre-commit --hook-type pre-push

# Run the checks to pass before you open a pull request.
check: hooks links version

# Run every check a pull request must pass. CI runs exactly this recipe.
ci: server check secrets deny mutants coverage

# Check that a ClickHouse server answers at the address in CLICKHOUSE_HOST and CLICKHOUSE_HTTP_PORT. It does not start one.
server:
    #!/usr/bin/env bash
    set -euo pipefail
    how_to_start() {
      # Single quotes keep the shell from running the command between the backticks.
      echo 'Start a throwaway server on this machine, for example with `clickhousectl local clickhouse start`, and set both variables to its address. CONTRIBUTING.md has the steps.'
    }
    for variable in CLICKHOUSE_HOST CLICKHOUSE_HTTP_PORT; do
      if [ -z "${!variable:-}" ]; then
        echo "$variable is not set."
        echo 'The tests that need a ClickHouse server read its address from CLICKHOUSE_HOST and CLICKHOUSE_HTTP_PORT.'
        how_to_start
        exit 1
      fi
    done
    # The request is written by hand so that this check needs no tool that must be installed.
    # Known limit: this waits without end if a program accepts the connection and never answers.
    reply=$( { exec 3<>"/dev/tcp/$CLICKHOUSE_HOST/$CLICKHOUSE_HTTP_PORT" && printf 'GET /ping HTTP/1.0\r\n\r\n' >&3 && cat <&3; } 2>/dev/null ) || reply=""
    if [[ "$reply" != *"Ok."* ]]; then
      echo "No ClickHouse server answers at $CLICKHOUSE_HOST:$CLICKHOUSE_HTTP_PORT, the address in CLICKHOUSE_HOST and CLICKHOUSE_HTTP_PORT."
      how_to_start
      exit 1
    fi

# The secret hook is left out of the recipe below. It reads only what is staged for a commit, so it
# runs when you commit, and `just secrets` scans the whole history.

# Run the git hooks on every file, each one once: file checks, format, lints, then tests.
hooks:
    SKIP=gitleaks pre-commit run --all-files --hook-stage pre-commit
    pre-commit run --all-files --hook-stage pre-push

# Check that every relative link in a Markdown file points at a file that exists.
links:
    #!/usr/bin/env bash
    set -euo pipefail
    broken=0
    # Git quotes a path that is not ASCII, and the quoted form names no file. The option turns that off.
    while IFS= read -r file; do
      dir=$(dirname "$file")
      while IFS= read -r link; do
        target="${link%%#*}"
        case "$target" in ""|http://*|https://*|mailto:*) continue ;; esac
        if [ ! -e "$dir/$target" ]; then
          echo "$file: broken link: $link"
          broken=1
        fi
      done < <(grep -o -E '\]\([^)]+\)' "$file" | sed -E 's/^\]\(//; s/\)$//' || true)
    done < <(git -c core.quotepath=false ls-files '*.md')
    exit "$broken"

# Check that every crate is still at version 0.0.0. The version changes only when the first release is prepared.
version:
    #!/usr/bin/env bash
    set -euo pipefail
    if ! grep -qx 'version = "0.0.0"' Cargo.toml; then
      echo "Cargo.toml: the workspace version is not 0.0.0"
      exit 1
    fi
    for manifest in crates/*/Cargo.toml; do
      if ! grep -qx 'version.workspace = true' "$manifest"; then
        echo "$manifest: the version must come from the workspace"
        exit 1
      fi
    done

# Scan the whole history for secrets. Needs gitleaks.
secrets:
    gitleaks git --redact --no-banner

# Audit the dependencies: known vulnerabilities, allowed licenses, allowed sources. Needs cargo-deny.
deny:
    cargo deny check

# Run mutation tests on the lines that differ from main. A mutant that no test catches fails. Needs cargo-mutants and a ClickHouse server.
mutants: server
    #!/usr/bin/env bash
    set -euo pipefail
    base=$(git merge-base origin/main HEAD)
    diff=$(mktemp)
    trap 'rm -f "$diff"' EXIT
    # Git quotes a path that is not ASCII, and cargo-mutants cannot read the quoted form. The option turns that off.
    git -c core.quotepath=false diff "$base" > "$diff"
    if [ ! -s "$diff" ]; then
      echo "No change against main, so there is nothing to mutate."
      exit 0
    fi
    cargo mutants --no-shuffle --in-diff "$diff" -- -- {{server_tests}}

# Check line coverage: 100% in housemartin-core and at least 99% across the workspace. Needs cargo-llvm-cov, the llvm-tools-preview component and a ClickHouse server.
coverage: server
    #!/usr/bin/env bash
    set -euo pipefail
    # With --no-report the tool keeps the data of earlier runs, and the report would count it. So clean first.
    cargo llvm-cov clean --workspace
    cargo llvm-cov --workspace --locked --no-report -- {{server_tests}}
    # The tool counts a crate with no measured line as 0%, so a core whose lines were not measured fails.
    if ! cargo llvm-cov report -p housemartin-core --show-missing-lines --fail-under-lines 100; then
      echo "housemartin-core: line coverage is below 100%, or none of its lines were measured."
      exit 1
    fi
    if ! cargo llvm-cov report --show-missing-lines --fail-under-lines 99; then
      echo "The workspace: line coverage is below 99%."
      exit 1
    fi

# Format the code.
fmt:
    cargo fmt --all

# Run the lints.
lint:
    cargo clippy --workspace --all-targets --locked -- -D warnings

# Run the tests. The tests that need a ClickHouse server are left out.
test:
    cargo test --workspace --locked

# Run every test, including the tests that need a ClickHouse server.
test-all: server
    cargo test --workspace --locked -- {{server_tests}}

# The recipe below is one command for the whole workspace, because `housemartin` depends on
# `housemartin-core`. One dry run for the workspace checks it against the core of this tree, and not
# against the one on crates.io.

# Package each crate without uploading it.
package:
    cargo publish --dry-run --workspace

# The recipe below writes conformance/captures/answers.json again. It reads the address of the server
# from CLICKHOUSE_HOST and CLICKHOUSE_HTTP_PORT, and it is not part of `just check` or `just ci`.

# Capture how a throwaway ClickHouse server reads the probes.
capture:
    cargo run --locked -p housemartin-core --example capture
