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
ci: check secrets vulnerabilities deny mutants

# Run every git hook on every file: file checks, secret scan, format, lints and tests.
hooks:
    pre-commit run --all-files --hook-stage pre-commit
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

# Scan the files for vulnerabilities, secrets and unsafe configuration. Needs trivy.
vulnerabilities:
    trivy fs --quiet --skip-version-check --scanners secret,vuln,misconfig --severity HIGH,CRITICAL --exit-code 1 --skip-dirs 'target,node_modules,.private,.*/skills' --skip-files .env .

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
