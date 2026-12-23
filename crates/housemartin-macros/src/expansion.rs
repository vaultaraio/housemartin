//! Turns the input of the macro into the code that stands for the source in the program.

use proc_macro2::{Literal, TokenStream, TokenTree};
use quote::quote;
use syn::LitStr;
use syn::parse::{ParseStream, Parser};

use super::folder;

/// The function behind the macro. `input` is the path of the library, as one token, and then the
/// folder as a string literal.
pub(crate) fn expand(
    manifest_folder: Option<&str>,
    input: TokenStream,
) -> syn::Result<TokenStream> {
    let (library, literal) = library_and_folder.parse2(input)?;
    let files = folder::read(manifest_folder, &literal.value())
        .map_err(|error| syn::Error::new(literal.span(), error))?;

    let paths = files.values().map(|file| &file.path);
    let names = files.keys();
    let bytes = files.values().map(|file| Literal::byte_string(&file.bytes));
    // The unused constants are there so that the compiler records each file as an input of the
    // program, and Cargo compiles it again when one changes (checked with Cargo 1.99.1 on
    // 23 December 2026).
    Ok(quote! {{
        #(const _: &[u8] = ::core::include_bytes!(#paths);)*
        #library::__private::built_in_source(&[#((#names, #bytes)),*])
    }})
}

fn library_and_folder(input: ParseStream) -> syn::Result<(TokenTree, LitStr)> {
    Ok((input.parse()?, input.parse()?))
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "linux")]
    use std::ffi::OsStr;
    use std::fs;
    #[cfg(unix)]
    use std::fs::Permissions;
    #[cfg(target_os = "linux")]
    use std::os::unix::ffi::OsStrExt;
    #[cfg(unix)]
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::path::Path;
    #[cfg(unix)]
    use std::path::PathBuf;

    use housemartin_core::{SourceError, TextProblem};

    use super::*;

    const CONFORMANCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../conformance");

    /// Calls the function behind the macro as the library does, with `library` in place of the
    /// path of the library.
    fn expand_folder(manifest_folder: Option<&str>, folder: &str) -> syn::Result<TokenStream> {
        expand(manifest_folder, quote!(library #folder))
    }

    /// The text of the compile error for a folder.
    fn refusal(manifest_folder: Option<&str>, folder: &str) -> String {
        expand_folder(manifest_folder, folder)
            .expect_err("the folder is refused")
            .to_string()
    }

    /// A folder of one test, removed with all that is in it when the test ends, also when it fails.
    #[cfg(unix)]
    struct TestFolder {
        path: PathBuf,
    }

    #[cfg(unix)]
    impl TestFolder {
        fn new(test: &str) -> Self {
            // Cargo gives an inline test no folder for temporary files (checked with Cargo 1.99.1
            // on 23 December 2026), so this one is in the system's folder for them.
            let path = std::env::temp_dir()
                .join(format!("housemartin-macros-{}-{test}", std::process::id()));
            // This fails if the folder is already there, so a test removes only what it made itself.
            fs::create_dir(&path).expect("the test makes its folder");
            Self { path }
        }

        fn write(&self, name: impl AsRef<Path>, contents: &str) -> PathBuf {
            let path = self.path.join(name);
            fs::write(&path, contents).expect("the test writes its file");
            path
        }

        fn refusal(&self) -> String {
            refusal(None, &self.path.display().to_string())
        }
    }

    #[cfg(unix)]
    impl Drop for TestFolder {
        fn drop(&mut self) {
            // A folder that stays behind must not fail a test.
            fs::remove_dir_all(&self.path).ok();
        }
    }

    #[test]
    fn a_relative_path_is_taken_from_the_manifest_folder_and_an_absolute_path_as_given() {
        let manifest_folder = format!("{CONFORMANCE}/read");
        let absolute = format!("{manifest_folder}/ignored-files/source");

        // The test does not run in `manifest_folder`, so a relative path that is taken from the
        // working folder finds nothing.
        let relative = expand_folder(Some(&manifest_folder), "ignored-files/source")
            .expect("the folder holds a source")
            .to_string();

        for other in [Some(env!("CARGO_MANIFEST_DIR")), None] {
            let expansion = expand_folder(other, &absolute).expect("the folder holds a source");
            assert_eq!(expansion.to_string(), relative);
        }
        assert_eq!(
            refusal(None, "ignored-files/source"),
            "the folder `ignored-files/source` was given as a relative path, and the folder of the package's manifest is not known because `CARGO_MANIFEST_DIR` is not set or is not valid UTF-8; give an absolute path, or compile with Cargo"
        );
    }

    #[test]
    fn a_folder_that_is_missing_or_is_a_file_is_refused_with_what_the_system_answered() {
        for name in ["missing", "Cargo.toml"] {
            let given = format!("{}/{name}", env!("CARGO_MANIFEST_DIR"));
            let answer = fs::read_dir(&given).expect_err("there is no folder to read");

            assert_eq!(
                refusal(None, &given),
                format!(
                    "could not read the folder `{given}`; give the path of the folder that holds the migration files, absolute or relative to the folder of the package's manifest, and make sure that the compiler may read it: {answer}"
                )
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn an_entry_that_cannot_be_read_is_refused_with_what_the_system_answered() {
        let folder = TestFolder::new("cannot-be-read");
        let migration = folder.write("0001_a.sql", "SELECT 1;\n-- housemartin:irreversible\n");
        fs::set_permissions(&migration, Permissions::from_mode(0o000))
            .expect("the test takes away the right to read its file");
        let answer = fs::read(&migration).expect_err(
            "the file cannot be read; this test cannot pass for a user who may read every file, \
             such as root",
        );

        assert_eq!(
            folder.refusal(),
            format!(
                "could not read `{}`; make sure that the compiler may read every file and every folder in the source folder, or move this one out of it: {answer}",
                migration.display()
            )
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_symbolic_link_is_refused_and_not_followed() {
        let folder = TestFolder::new("symbolic-link");
        let migration = folder.write("0001_a.sql", "SELECT 1;\n-- housemartin:irreversible\n");
        // The core refuses a file in a subfolder. The error for the link comes first, because every
        // entry is read before the core sees a file.
        fs::create_dir(folder.path.join("sub")).expect("the test makes a subfolder");
        folder.write("sub/0002_b.sql", "SELECT 2;\n-- housemartin:irreversible\n");
        let link = folder.path.join("0003_c.sql");
        symlink(&migration, &link).expect("the test makes a symbolic link");

        assert_eq!(
            folder.refusal(),
            format!(
                "`{}` is neither a file nor a folder, and a symbolic link inside the folder is such an entry; put the file itself in the folder in place of a link, and move anything else out of the source folder",
                link.display()
            )
        );
    }

    // This test runs on Linux only, because APFS on macOS refuses to create a file with such a name,
    // with "Illegal byte sequence (os error 92)" (checked on macOS 27.2.1 on 22 December 2026).
    #[cfg(target_os = "linux")]
    #[test]
    fn a_name_that_is_not_utf8_is_refused() {
        let folder = TestFolder::new("name-not-utf8");
        let file = folder.write(OsStr::from_bytes(b"0001_\xFF.sql"), "SELECT 1;\n");

        assert_eq!(
            folder.refusal(),
            format!(
                "the name of `{}` is not valid UTF-8; rename it, or move it out of the source folder",
                file.display()
            )
        );
    }

    #[test]
    fn an_error_of_the_source_is_refused_with_the_message_of_the_core() {
        let cases = [
            (
                "read/path-separator",
                SourceError::PathSeparator {
                    file: "sub/0001_a.sql".into(),
                },
            ),
            ("read/version-gap", SourceError::VersionGap { missing: 3 }),
            (
                "read/settings-unknown-key",
                SourceError::UnknownSetting {
                    key: "database".into(),
                },
            ),
            (
                "statements/bad-marker-misspelled",
                SourceError::BadText {
                    file: "0001_a.sql".into(),
                    line: 2,
                    problem: TextProblem::BadMarker,
                },
            ),
        ];

        for (case, error) in cases {
            let folder = format!("{CONFORMANCE}/{case}/source");

            assert_eq!(refusal(None, &folder), error.to_string(), "{case}");
        }
    }

    #[test]
    fn the_expansion_tracks_each_file_and_gives_each_name_with_its_bytes() {
        let folder = "../../conformance/read/ignored-files/source";
        let names = [
            ".keep",
            "0001_a.sql",
            "0002_b.sql.bak",
            "README.md",
            "fuß.md",
            "notes",
            "sql",
        ];
        let paths: Vec<String> = names
            .iter()
            .map(|name| {
                let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join(folder);
                folder.join(name).display().to_string()
            })
            .collect();
        let bytes: Vec<Literal> = paths
            .iter()
            .map(|path| Literal::byte_string(&fs::read(path).expect("the test reads the file")))
            .collect();

        let expansion = expand_folder(Some(env!("CARGO_MANIFEST_DIR")), folder)
            .expect("the folder holds a source");

        let expected = quote! {{
            #(const _: &[u8] = ::core::include_bytes!(#paths);)*
            library::__private::built_in_source(&[#((#names, #bytes)),*])
        }};
        assert_eq!(expansion.to_string(), expected.to_string());
    }
}
