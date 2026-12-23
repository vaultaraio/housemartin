//! The command `housemartin`: the command line of the library, with the source read from the folder
//! that `--source` names.

#![forbid(unsafe_code)]

use std::process::ExitCode;

use housemartin::__private::CommandLine;

fn main() -> ExitCode {
    let build = concat!(env!("CARGO_BIN_NAME"), " ", env!("CARGO_PKG_VERSION"));
    CommandLine::with_source_folder(build).run_as_process()
}
