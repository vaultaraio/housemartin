//! `source!` writes the files of a source into a program as data. The code here makes the source
//! from that data when the program runs.

use std::collections::BTreeMap;

use housemartin_core::Source;

/// Makes the source of `files`, each with its name in the source and its bytes. Only the code that
/// `source!` writes calls this.
///
/// # Panics
/// If the core refuses the files. `source!` had the core accept the same files when the program was
/// compiled, so this happens only when the macro and this library are not of one release.
#[must_use]
pub fn built_in_source(files: &[(&str, &[u8])]) -> Source {
    let files: BTreeMap<String, Vec<u8>> = files
        .iter()
        .map(|&(name, bytes)| (name.to_owned(), bytes.to_vec()))
        .collect();
    Source::read(files).unwrap_or_else(|error| {
        panic!(
            "the source that `source!` put into this program is refused: {error}; `source!` accepted the same files when the program was compiled, so `housemartin` and `housemartin-macros` are not of one version here: compile the program again with both at the same version"
        )
    })
}
