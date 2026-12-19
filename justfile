# The everyday commands of this repository. Run `just` to list them.

# List the recipes.
default:
    @just --list --unsorted

# Install the git hooks. Run this once after you clone.
setup:
    pre-commit install --hook-type pre-commit --hook-type pre-push

# Run every check a pull request must pass. CI runs exactly this recipe.
check: hooks secrets links version

# Run every git hook on every file: file checks, format, lints, tests and the scanners.
hooks:
    pre-commit run --all-files --hook-stage pre-commit
    pre-commit run --all-files --hook-stage pre-push

# Scan the whole history for secrets.
secrets:
    gitleaks git --redact --no-banner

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
