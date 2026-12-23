//! Compares a source that is built into this test program with the source read from the same
//! folder when the test runs.

use std::path::Path;

use housemartin::Source;

/// The source built in from a folder and the source read from that folder. The folder is relative
/// to the folder of this package's manifest.
macro_rules! built_and_read {
    ($folder:literal) => {{
        let built: Source = housemartin::source!($folder);
        let read = housemartin::read_folder(Path::new(env!("CARGO_MANIFEST_DIR")).join($folder))
            .expect("the folder holds a source");
        assert_eq!(
            built, read,
            "{}: if a file was added to this folder, run `cargo clean -p housemartin` and then the tests, because Cargo does not compile again for an added file",
            $folder
        );
        built
    }};
}

#[test]
fn a_source_built_into_the_binary_equals_the_source_read_from_its_folder() {
    let sample = built_and_read!("migrations");
    built_and_read!("../../conformance/read/settings-all-keys/source");
    built_and_read!("../../conformance/read/ignored-files/source");
    built_and_read!("../../conformance/checksum/byte-order-mark-and-crlf/source");

    // Two empty sources would be equal too.
    let names: Vec<&str> = sample.migrations().iter().map(|one| one.name()).collect();
    assert_eq!(names, ["create_trades"]);
}

// The macro never gives the hidden function files that the core refuses, so only a direct call
// shows what a program does when the library and the macro crate disagree.
#[test]
#[should_panic(
    expected = "is refused: migration file `0001_a.sql` ends on line 2 without a marker"
)]
fn a_built_in_source_that_the_core_refuses_stops_the_program_and_says_why() {
    let _source = housemartin::__private::built_in_source(&[("0001_a.sql", b"SELECT 1;\n")]);
}
