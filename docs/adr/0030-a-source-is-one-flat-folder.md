# 0030 A source is one flat folder

Accepted 19 December 2026.

## Context
If files in subfolders were ignored, a migration moved into a subfolder would stop running without a message. If they were read, two files in different subfolders could carry the same version, and the result would depend on how each implementation walks the folders.

## Decision
Every file of a source sits directly in the source folder. An implementation is given the files of subfolders too, named by their path, and it refuses any name that holds `/` or `\\` with `path-separator`, whatever kind of file it is.

## Consequences
- A stray subfolder is an error that names the file, not a silent skip.
- A source reads the same on every operating system.
- A team that wants to group its migrations does it in their names.
