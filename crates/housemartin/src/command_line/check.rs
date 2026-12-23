//! `check` says whether a source is sound. Reading the source made every check, so what is left is
//! to say so.

use std::io::Write;

use super::error::{CommandLineError, write_result};
use crate::Source;

pub(super) fn check(source: &Source, out: &mut dyn Write) -> Result<(), CommandLineError> {
    let count = source.migrations().len();
    let noun = if count == 1 {
        "migration"
    } else {
        "migrations"
    };
    write_result(out, format_args!("the source is sound: {count} {noun}\n"))
}
