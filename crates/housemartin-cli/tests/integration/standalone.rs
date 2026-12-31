//! The standalone tool as a process: its own name and version, the source folder that it takes when
//! none is named, and what it reads from its environment, its standard input and the certificates of
//! the system.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use housemartin::FolderError;

/// A folder of one test, removed with all that is in it when the test ends, also when it fails.
struct TestFolder {
    path: PathBuf,
}

impl TestFolder {
    fn new(test: &str) -> Self {
        let path = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("standalone-{}-{test}", std::process::id()));
        // This fails if the folder is already there, so a test removes only what it made itself.
        fs::create_dir(&path)
            .unwrap_or_else(|error| panic!("the test cannot make {}: {error}", path.display()));
        Self { path }
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        // A folder that stays behind must not fail a test.
        fs::remove_dir_all(&self.path).ok();
    }
}

/// Runs the tool in `folder` and gives its status, standard output and standard error.
fn housemartin(folder: &Path, arguments: &[&str]) -> (Option<i32>, String, String) {
    housemartin_with(folder, arguments, &[])
}

/// [`housemartin`] with these variables set. The variables that name a server or certificates are
/// otherwise unset, and standard input is empty.
fn housemartin_with(
    folder: &Path,
    arguments: &[&str],
    variables: &[(&str, &str)],
) -> (Option<i32>, String, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_housemartin"));
    for name in [
        "HOUSEMARTIN_URL",
        "HOUSEMARTIN_USER",
        "HOUSEMARTIN_DATABASE",
        "HOUSEMARTIN_PASSWORD",
        "HOUSEMARTIN_CLUSTER",
        "SSL_CERT_FILE",
        "SSL_CERT_DIR",
    ] {
        command.env_remove(name);
    }
    let output = command
        .envs(variables.iter().copied())
        .stdin(Stdio::null())
        .args(arguments)
        .current_dir(folder)
        .output()
        .unwrap_or_else(|error| panic!("the housemartin binary does not start: {error}"));
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn the_tool_makes_a_migration_and_checks_it_in_the_default_folder() {
    let folder = TestFolder::new("default-folder");
    let written = Path::new("migrations").join("0001_create_trades.sql");

    let (status, out, err) = housemartin(&folder.path, &["new", "create trades"]);
    assert_eq!(status, Some(0), "{err}");
    assert_eq!(out, format!("{}\n", written.display()));
    assert_eq!(err, "");
    assert!(folder.path.join(&written).is_file());

    let (status, out, err) = housemartin(&folder.path, &["check"]);
    assert_eq!(status, Some(1), "{out}");
    assert_eq!(out, "");
    assert!(err.starts_with("error (empty-up): "), "{err}");
}

#[test]
fn the_version_is_the_name_and_the_version_of_the_tool() {
    let folder = TestFolder::new("version");

    let ran = housemartin(&folder.path, &["--version"]);

    let version = format!("housemartin {}\n", env!("CARGO_PKG_VERSION"));
    assert_eq!(ran, (Some(0), version, String::new()));
}

#[test]
fn a_default_folder_that_is_not_there_gets_the_hint_to_make_it() {
    let folder = TestFolder::new("missing-default-folder");

    let ran = housemartin(&folder.path, &["check"]);

    let error = fs::read_dir(folder.path.join("migrations")).expect_err("there is no such folder");
    let error = FolderError::FolderNotRead {
        path: "migrations".into(),
        error,
    };
    let program = format!("housemartin{}", std::env::consts::EXE_SUFFIX);
    let err = format!(
        "error (folder-not-read): {error}\n\
         hint: to make the folder and its first migration, run this command with a name of your own in place of `<name>`; to read another folder, give `--source <folder>`:\n\
         \x20 {program} new \"<name>\"\n"
    );
    assert_eq!(ran, (Some(1), String::new(), err));
}

/// Makes the folder `migrations`, which with no file is a sound source.
fn empty_source(folder: &Path) -> PathBuf {
    let migrations = folder.join("migrations");
    fs::create_dir(&migrations)
        .unwrap_or_else(|error| panic!("the test cannot make {}: {error}", migrations.display()));
    migrations
}

/// Writes a file into `folder` and gives its path as text, to name it in a variable.
fn file_in(folder: &Path, name: &str, contents: &str) -> String {
    let path = folder.join(name);
    fs::write(&path, contents)
        .unwrap_or_else(|error| panic!("the test cannot write {}: {error}", path.display()));
    path.into_os_string()
        .into_string()
        .unwrap_or_else(|path| panic!("the path is not UTF-8: {}", path.display()))
}

#[test]
fn the_tool_reads_the_environment_and_the_standard_input_of_its_process() {
    let folder = TestFolder::new("process");
    empty_source(&folder.path);

    let (status, out, err) = housemartin_with(
        &folder.path,
        &["status"],
        &[("HOUSEMARTIN_URL", "http://someone@127.0.0.1:1/")],
    );
    assert_eq!((status, out.as_str()), (Some(1), ""));
    assert!(err.starts_with("error (credentials-in-address): "), "{err}");

    let (status, out, err) = housemartin(
        &folder.path,
        &["status", "--url", "http://127.0.0.1:1/", "--ask-password"],
    );
    assert_eq!((status, out.as_str()), (Some(1), ""));
    assert!(err.starts_with("error (not-a-terminal): "), "{err}");
}

#[test]
fn an_https_address_with_no_root_certificate_is_refused_and_does_not_panic() {
    let folder = TestFolder::new("no-root-certificates");
    empty_source(&folder.path);
    let empty = file_in(&folder.path, "empty.pem", "");
    // A block with the right marks whose content is the base64 of the words "not a certificate".
    let not_a_certificate = file_in(
        &folder.path,
        "not-a-certificate.pem",
        "-----BEGIN CERTIFICATE-----\nbm90IGEgY2VydGlmaWNhdGU=\n-----END CERTIFICATE-----\n",
    );

    for certificates in [&empty, &not_a_certificate] {
        let (status, out, err) = housemartin_with(
            &folder.path,
            &["status", "--url", "https://127.0.0.1:1/"],
            &[("SSL_CERT_FILE", certificates)],
        );

        assert_eq!((status, out.as_str()), (Some(1), ""), "{err}");
        assert!(
            err.starts_with("error (no-root-certificates): ") && !err.contains("panicked"),
            "{err}"
        );
    }
}

#[test]
#[ignore = "needs a ClickHouse server"]
fn an_http_address_needs_no_root_certificate() {
    let read = |name: &str| {
        std::env::var(name).unwrap_or_else(|error| panic!("cannot read {name}: {error}"))
    };
    let url = format!(
        "http://{}:{}/",
        read("CLICKHOUSE_HOST"),
        read("CLICKHOUSE_HTTP_PORT")
    );
    let folder = TestFolder::new("plain-client");
    let migrations = empty_source(&folder.path);
    // No server holds this database, so the status reads an empty ledger and changes nothing.
    let settings = format!("ledger_database = \"hm_ledger_{}\"\n", std::process::id());
    file_in(&migrations, "housemartin.toml", &settings);
    let empty = file_in(&folder.path, "empty.pem", "");

    let (status, out, err) = housemartin_with(
        &folder.path,
        &["status", "--url", &url],
        &[("SSL_CERT_FILE", &empty)],
    );

    assert_eq!((status, err.as_str()), (Some(0), ""));
    assert!(out.starts_with(&format!("server: {url}\n")), "{out}");
}
