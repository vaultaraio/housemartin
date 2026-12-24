//! `check` says whether a source is sound. Reading the source made every check, so what is left is
//! to say so.

use std::io::Write;

use super::text::counted;
use crate::Source;
use crate::command_line::error::{CommandLineError, write_result};

pub(super) fn check(source: &Source, out: &mut dyn Write) -> Result<(), CommandLineError> {
    let migrations = counted(source.migrations().len());
    write_result(out, format_args!("the source is sound: {migrations}\n"))
}
