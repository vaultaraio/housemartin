//! A status that cannot be read or cannot be written: the error goes to standard error, and
//! standard output stays empty.

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::process::ExitCode;

use housemartin::clickhouse::Client;

use super::two_files;
use crate::command_line::{
    folder_with, program, run, run_apart, server_url, status_of_folder, tool,
};
use crate::server::free_port;
use crate::target::{DatabaseUser, Target};

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn an_error_of_the_status_goes_through_the_frame() {
    let target = Target::new().await;
    let ledger = &target.ledger;
    target.up(&two_files()).await;
    let user = DatabaseUser::new(&target).await;
    let folder = folder_with("status-errors", ledger, &two_files());
    let url = server_url();
    // Compares the command line with these options and the library with a client that says the same.
    let assert_fails = async |kind: &str, options: &[&str], client: Client| {
        let error = housemartin::runner!(client, target.source(&two_files()))
            .status()
            .await
            .expect_err("the status fails");
        assert_eq!(error.kind(), kind);

        for json in [&[][..], &["--json"]] {
            let typed: Vec<&str> = options.iter().chain(json).copied().collect();

            let ran = run_apart(tool(), &status_of_folder(&folder, &url, &typed)).await;

            assert_eq!(ran.status, ExitCode::FAILURE, "{}", ran.out);
            assert_eq!(ran.out, "");
            assert_eq!(ran.err, format!("error ({kind}): {error}\n"));
        }
    };

    let refused_user = target.client.clone().with_user(&user.name);
    assert_fails("request-failed", &["--user", &user.name], refused_user).await;

    target
        .execute(&format!("ALTER TABLE {ledger}.ledger DELETE WHERE seq = 2"))
        .await;
    assert_fails("sequence-number-gap", &[], target.client.clone()).await;
}

#[test]
fn a_server_that_does_not_answer_is_an_error_of_the_frame() {
    let address = format!("http://127.0.0.1:{}/", free_port());

    for json in [&[][..], &["--json"]] {
        let mut arguments = vec!["status", "--url", address.as_str()];
        arguments.extend(json);

        let ran = run(&program(), &arguments);

        assert_eq!(ran.status, ExitCode::FAILURE, "{}", ran.out);
        assert_eq!(ran.out, "");
        assert!(
            ran.err.starts_with("error (server-not-answering): "),
            "{}",
            ran.err
        );
    }
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_json_status_that_cannot_be_written_is_an_error() {
    let target = Target::new().await;
    let folder = folder_with("status-not-written", &target.ledger, &[]);
    // A file that is open for reading only refuses every write.
    let refuses = File::open(folder.write("out", "")).expect("the test opens its file");
    let url = server_url();
    let arguments = status_of_folder(&folder, &url, &["--json"]);

    let (status, err) = tokio::task::spawn_blocking(move || {
        let (mut out, mut err) = (refuses, Vec::new());
        let arguments = std::iter::once(OsStr::new("housemartin"))
            .chain(arguments.iter().map(OsString::as_os_str));
        let status = tool().run(arguments, &mut out, &mut err);
        (status, String::from_utf8_lossy(&err).into_owned())
    })
    .await
    .expect("the command line does not panic");

    assert_eq!(status, ExitCode::FAILURE);
    assert!(err.starts_with("error (output-not-written): "), "{err}");
}
