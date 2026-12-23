//! A whole program with a built-in source and the command line: run it with `--help`.

fn main() -> std::process::ExitCode {
    housemartin::command_line!(housemartin::source!("migrations"))
}
