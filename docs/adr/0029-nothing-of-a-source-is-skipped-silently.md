# 0029 Nothing that belongs to a source is skipped without a message

Accepted 19 December 2026.

## Context
A file that does not end in `.sql` is not a migration and is ignored, so a source folder may hold a README. On a file system that ignores letter case, a migration saved as `0002_b.SQL` or a settings file saved as `Housemartin.toml` looks right to its author. If such a file were ignored, a migration would never run, or the source would silently use the default settings.

## Decision
- A name that ends in `.sql` in any ASCII letter case is a migration and must have a valid name, with the suffix in lowercase. `0002_b.SQL` is refused with `bad-file-name`.
- A name that differs from `housemartin.toml` only in ASCII letter case is refused with `bad-settings-file-name`.

## Consequences
- A mistake in a file's name is an error that names the file.
- Only ASCII letters are folded, so the rule is the same in every language.
- A file with an unrelated name, such as `README.md` or `0002_b.sql.bak`, is still ignored.
