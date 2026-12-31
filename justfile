# The everyday commands of this repository. Run `just` to list them.
#
# `just check` needs a Rust toolchain, with the C compiler that it needs to link, just and pre-commit.
# `just ci` adds the checks that need more tools, a ClickHouse server and the cluster for the tests. CI installs
# those tools, starts the server and the cluster and then runs `just ci`.

# A test that needs a ClickHouse server is marked `#[ignore]`, so `cargo test` leaves it out and says so, and
# `just check` needs no server. This flag makes a test run include those tests. It is the one place that holds
# that choice: each recipe below that runs those tests passes it on.
server_tests := "--include-ignored"

# The cluster for the tests: three servers on this machine in two shards, with a keeper inside the first one.
# The second cluster adds an address where nothing listens. This block is the one place for the defaults.
# The two ports of the keeper are for its clients, then for its own raft protocol.
export CLICKHOUSE_CLUSTER_PROGRAM := env("CLICKHOUSE_CLUSTER_PROGRAM", "clickhouse")
export CLICKHOUSE_CLUSTER_FOLDER := env("CLICKHOUSE_CLUSTER_FOLDER", justfile_directory() / ".cluster")
export CLICKHOUSE_CLUSTER_HTTP_PORTS := env("CLICKHOUSE_CLUSTER_HTTP_PORTS", "24131 24132 24133")
export CLICKHOUSE_CLUSTER_NATIVE_PORTS := env("CLICKHOUSE_CLUSTER_NATIVE_PORTS", "24001 24002 24003")
export CLICKHOUSE_CLUSTER_INTERSERVER_PORTS := env("CLICKHOUSE_CLUSTER_INTERSERVER_PORTS", "24011 24012 24013")
export CLICKHOUSE_CLUSTER_KEEPER_PORTS := env("CLICKHOUSE_CLUSTER_KEEPER_PORTS", "24181 24234")
export CLICKHOUSE_CLUSTER_NO_SERVER_PORT := env("CLICKHOUSE_CLUSTER_NO_SERVER_PORT", "24099")
export CLICKHOUSE_CLUSTER_NAME := env("CLICKHOUSE_CLUSTER_NAME", "hm_tests")
export CLICKHOUSE_CLUSTER_NAME_WITH_NO_SERVER := env("CLICKHOUSE_CLUSTER_NAME_WITH_NO_SERVER", "hm_tests_with_no_server")

# List the recipes.
default:
    @just --list --unsorted

# Install the git hooks. Run this once after you clone.
setup:
    pre-commit install --hook-type pre-commit --hook-type pre-push

# Run the checks to pass before you open a pull request.
check: hooks links version

# Run every check a pull request must pass. CI runs exactly this recipe.
ci: server cluster check secrets deny mutants coverage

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

# Check that the three servers of the cluster for the tests answer. It does not start them.
cluster:
    #!/usr/bin/env bash
    set -euo pipefail
    # The query reads the keeper, so that this passes only when a test can use replicated tables.
    # Known limit: this waits without end if a program accepts the connection and never answers.
    query="SELECT count() FROM system.zookeeper WHERE path = '/'"
    for port in $CLICKHOUSE_CLUSTER_HTTP_PORTS; do
      reply=$( { exec 3<>"/dev/tcp/127.0.0.1/$port" && printf 'POST / HTTP/1.0\r\nContent-Length: %s\r\n\r\n%s' "${#query}" "$query" >&3 && cat <&3; } 2>/dev/null ) || reply=""
      if [[ "$reply" != "HTTP/1.0 200 "* ]]; then
        echo "No server of the cluster for the tests answers at 127.0.0.1:$port."
        echo 'Start the cluster with `just cluster-start`. CONTRIBUTING.md has the steps.'
        exit 1
      fi
    done

# Start the cluster for the tests. A server that already runs is left as it is. Needs the clickhouse program.
cluster-start:
    #!/usr/bin/env bash
    set -euo pipefail
    if ! command -v "$CLICKHOUSE_CLUSTER_PROGRAM" > /dev/null; then
      echo "Cannot run $CLICKHOUSE_CLUSTER_PROGRAM. Set CLICKHOUSE_CLUSTER_PROGRAM to the clickhouse program."
      exit 1
    fi
    http=($CLICKHOUSE_CLUSTER_HTTP_PORTS)
    native=($CLICKHOUSE_CLUSTER_NATIVE_PORTS)
    interserver=($CLICKHOUSE_CLUSTER_INTERSERVER_PORTS)
    keeper=($CLICKHOUSE_CLUSTER_KEEPER_PORTS)
    replica() { echo "<replica><host>127.0.0.1</host><port>$1</port></replica>"; }
    shards="<shard>$(replica "${native[0]}")$(replica "${native[1]}")</shard><shard>$(replica "${native[2]}")</shard>"
    with_no_server="$shards<shard>$(replica "$CLICKHOUSE_CLUSTER_NO_SERVER_PORT")</shard>"
    for number in 1 2 3; do
      folder="$CLICKHOUSE_CLUSTER_FOLDER/$number"
      # After a restart of the machine another process can have the ID in the pid file, so the command line must match too.
      if pgrep -F "$folder/pid" -f "/$number/config\.xml" > /dev/null 2>&1; then continue; fi
      mkdir -p "$folder"
      keeper_server=""
      if [ "$number" = 1 ]; then
        keeper_server="<keeper_server>
        <tcp_port>${keeper[0]}</tcp_port>
        <server_id>1</server_id>
        <raft_configuration>
          <server><id>1</id><hostname>127.0.0.1</hostname><port>${keeper[1]}</port></server>
        </raft_configuration>
      </keeper_server>"
      fi
      cat > "$folder/config.xml" <<XML
    <clickhouse>
      <logger><level>information</level><console>1</console></logger>
      <listen_host>127.0.0.1</listen_host>
      <interserver_http_host>127.0.0.1</interserver_http_host>
      <!-- Without this the raft port of the keeper listens on every address (27.1.1.785, 31 December 2026). -->
      <interserver_listen_host>127.0.0.1</interserver_listen_host>
      <http_port>${http[number - 1]}</http_port>
      <tcp_port>${native[number - 1]}</tcp_port>
      <interserver_http_port>${interserver[number - 1]}</interserver_http_port>
      <path>$folder/</path>
      <users><default><password/><profile>default</profile><quota>default</quota></default></users>
      <profiles><default/></profiles>
      <quotas><default/></quotas>
      <macros><shard>$((number == 3 ? 2 : 1))</shard><replica>$number</replica></macros>
      <zookeeper><node><host>127.0.0.1</host><port>${keeper[0]}</port></node></zookeeper>
      <distributed_ddl><path>/clickhouse/task_queue/ddl</path></distributed_ddl>
      $keeper_server
      <remote_servers>
        <$CLICKHOUSE_CLUSTER_NAME>$shards</$CLICKHOUSE_CLUSTER_NAME>
        <$CLICKHOUSE_CLUSTER_NAME_WITH_NO_SERVER>$with_no_server</$CLICKHOUSE_CLUSTER_NAME_WITH_NO_SERVER>
      </remote_servers>
    </clickhouse>
    XML
      # Without this variable the program runs the server as a child process, and $! is not the ID of the server.
      CLICKHOUSE_WATCHDOG_ENABLE=0 nohup "$CLICKHOUSE_CLUSTER_PROGRAM" server --config-file="$folder/config.xml" \
        > "$folder/server.log" 2>&1 < /dev/null &
      echo $! > "$folder/pid"
    done
    for attempt in $(seq 1 60); do
      if "{{just_executable()}}" cluster > /dev/null 2>&1; then exit 0; fi
      sleep 1
    done
    if ! "{{just_executable()}}" cluster; then
      echo "The logs are $CLICKHOUSE_CLUSTER_FOLDER/<number>/server.log."
      exit 1
    fi

# Stop the cluster for the tests: only the processes whose IDs `just cluster-start` wrote down.
cluster-stop:
    #!/usr/bin/env bash
    set -euo pipefail
    # The first server ends last, because the others use its keeper.
    for number in 3 2 1; do
      pid_file="$CLICKHOUSE_CLUSTER_FOLDER/$number/pid"
      if pgrep -F "$pid_file" -f "/$number/config\.xml" > /dev/null 2>&1; then
        kill "$(cat "$pid_file")"
        while pgrep -F "$pid_file" -f "/$number/config\.xml" > /dev/null; do sleep 1; done
      fi
      rm -f "$pid_file"
    done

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

# Run mutation tests on the lines that differ from main. A mutant that no test catches fails. Needs cargo-mutants, a ClickHouse server and the cluster.
mutants: server cluster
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
    # Without --gitignore=true each copy of the tree holds the data of the running cluster (cargo-mutants 27.1.0, 31 December 2026).
    cargo mutants --no-shuffle --gitignore=true --in-diff "$diff" -- -- {{server_tests}}

# Check line coverage: 100% in housemartin-core and at least 99% across the workspace. Needs cargo-llvm-cov, a ClickHouse server and the cluster.
coverage: server cluster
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

# Run every test, including the tests that need a ClickHouse server or the cluster.
test-all: server cluster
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
