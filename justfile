# The everyday commands of this repository. Run `just` to list them.
#
# `just check` needs only a Rust toolchain, just and pre-commit.
# `just ci` adds the checks that need more tools. CI installs those tools and runs it.

# List the recipes.
default:
    @just --list --unsorted

# Install the git hooks. Run this once after you clone.
setup:
    pre-commit install --hook-type pre-commit --hook-type pre-push

# Run the checks to pass before you open a pull request.
check: hooks links version

# Run every check a pull request must pass. CI runs exactly this recipe.
ci: check secrets deny mutants coverage

# Run the git hooks on every file, each one once: file checks, format, lints, then tests.
# The secret hook is left out here. It reads only what is staged for a commit, so it runs when you commit.
hooks:
    SKIP=gitleaks pre-commit run --all-files --hook-stage pre-commit
    pre-commit run --all-files --hook-stage pre-push

# Check that every relative link in a Markdown file points at a file that exists.
links:
    #!/usr/bin/env bash
    set -euo pipefail
    broken=0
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
    done < <(git ls-files '*.md')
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

# Run mutation tests on the lines that differ from main. A mutant that no test catches fails. Needs cargo-mutants.
mutants:
    #!/usr/bin/env bash
    set -euo pipefail
    base=$(git merge-base origin/main HEAD)
    diff=$(mktemp)
    trap 'rm -f "$diff"' EXIT
    git diff "$base" > "$diff"
    if [ ! -s "$diff" ]; then
      echo "No change against main, so there is nothing to mutate."
      exit 0
    fi
    cargo mutants --no-shuffle --in-diff "$diff"

# Check line coverage: 100% in housemartin-core and at least 99% across the workspace. Needs cargo-llvm-cov and the llvm-tools-preview component.
coverage:
    #!/usr/bin/env bash
    set -euo pipefail
    core_sources=crates/housemartin-core/src
    # On macOS, grep exits with 1 when the folder is missing, which reads the same as a core with only comments. So make sure the core is there first.
    if [ ! -f "$core_sources/lib.rs" ]; then
      echo "$core_sources/lib.rs not found, so the coverage of the core cannot be checked."
      exit 1
    fi
    # With --no-report the tool keeps the data of earlier runs, and the report would count it. So clean first.
    cargo llvm-cov clean --workspace
    cargo llvm-cov --workspace --locked --no-report
    # The tool counts a crate with no measured line as 0%, so the core's floor applies once the core holds a line that is not blank and not a // comment.
    # From then on, a core whose lines were not measured fails.
    status=0
    grep -rqvE '^[[:space:]]*(//.*)?$' --include='*.rs' "$core_sources" || status=$?
    case "$status" in
      0)
        if ! cargo llvm-cov report -p housemartin-core --show-missing-lines --fail-under-lines 100; then
          echo "housemartin-core: line coverage is below 100%, or none of its lines were measured."
          exit 1
        fi
        ;;
      1) echo "housemartin-core holds only comments, so it has no line to measure." ;;
      *) exit "$status" ;;
    esac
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

# Run the tests.
test:
    cargo test --workspace --locked

# Package each crate without uploading it.
package:
    cargo publish --dry-run -p housemartin-core
    cargo publish --dry-run -p housemartin-macros
    cargo publish --dry-run -p housemartin
    cargo publish --dry-run -p housemartin-cli
