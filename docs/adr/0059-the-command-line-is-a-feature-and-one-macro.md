# 0059 The command line is a feature and one macro

Accepted 23 December 2026.

## Context
Record 0009 gives a program with a built-in source the commands from one line, and makes the parser an optional part of the library. The build of such a program is its package name and version (record 0049).

## Decision
- The command line is behind the feature `cli` of `housemartin`, off by default. The parser, `clap`, is a dependency of that feature only.
- A program writes `housemartin::command_line!(source)` as its `main`, an expression of type `std::process::ExitCode`. It is a macro, as `runner!` is, because only a macro reads the package name and version of the calling program when it is compiled.
- The standalone tool turns the feature on and calls the same code, with the source read from a folder. It asks for exactly its own version of the library, because it calls a hidden item.
- A program with a built-in source has the commands that work on a source, and no `--source` and no `new`: its source is in the program, and `new` writes a file into a source folder.

## Consequences
- A program that does not turn the feature on compiles no parser.
- The work is one function that takes the arguments and two writers and returns the status, so a test calls it in one process.
- The tests are in `housemartin`, which depends on itself as a dev-dependency to turn the feature on for them.
- A program cannot yet give the command line a build text of its own. A second form of the macro can add it.
