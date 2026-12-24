//! How a command line is told its server: the address, the user, the database and the password,
//! and what is refused before any request.

use std::ffi::OsString;
use std::process::ExitCode;

use housemartin::__private::{CommandLine, Environment, Terminal};

use super::{
    Ran, environment, folder_with, no_shown_question, program, run, run_apart, server_url, tool,
    typed_with_folder,
};
use crate::server::free_port;
use crate::target::{DatabaseUser, Target};

/// The password of the database users of these tests, on a throwaway server.
const PASSWORD: &str = "a-test-password";

/// One migration that a ledger can hold.
fn one_file() -> [(&'static str, String); 1] {
    let sql = String::from("SELECT 1;\n-- housemartin:irreversible\n");
    [("0001_first.sql", sql)]
}

/// Checks that the command ended with status 0 and printed exactly this.
#[track_caller]
fn printed(ran: &Ran, text: &str) {
    assert_eq!(ran.status, ExitCode::SUCCESS, "{}", ran.err);
    assert_eq!(ran.err, "");
    assert_eq!(ran.out, text);
}

/// The text of a status of a target whose ledger holds nothing of the one file.
fn pending_text(url: &str, ledger: &str) -> String {
    format!(
        "server: {url}\n\
         ledger database: {ledger}\n\
         lock: none\n\
         migrations:\n\
         \x20 1  first  pending\n\
         an up would apply 1 migration\n"
    )
}

/// The text of a status of a target on which the one file is applied.
fn applied_text(url: &str, ledger: &str) -> String {
    format!(
        "server: {url}\n\
         ledger database: {ledger}\n\
         lock: none\n\
         migrations:\n\
         \x20 1  first  applied\n\
         an up has nothing to do\n"
    )
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn the_address_comes_from_the_flag_and_else_from_the_variable() {
    let target = Target::new().await;
    let folder = folder_with("server-address", &target.ledger, &one_file());
    let url = server_url();
    let elsewhere = format!("http://127.0.0.1:{}/", free_port());
    let source = folder.path.as_os_str().to_owned();
    let read =
        |variable: &str| tool().with_environment(environment(&[("HOUSEMARTIN_URL", variable)]));
    let typed = |options: &[&str]| {
        let mut arguments = vec![OsString::from("--source"), source.clone(), "status".into()];
        arguments.extend(options.iter().map(OsString::from));
        arguments
    };

    let ran = run_apart(read(&url), &typed(&[])).await;
    printed(&ran, &pending_text(&url, &target.ledger));

    let ran = run_apart(read(&elsewhere), &typed(&["--url", &url])).await;
    printed(&ran, &pending_text(&url, &target.ledger));

    let ran = run_apart(read(&url), &typed(&["--url", &elsewhere])).await;
    refused(&ran, "server-not-answering");
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn the_user_comes_from_the_flag_and_else_from_the_variable() {
    let target = Target::new().await;
    target.up(&one_file()).await;
    let (typed, set) = (
        DatabaseUser::new(&target).await,
        DatabaseUser::new(&target).await,
    );
    let folder = folder_with("server-user", &target.ledger, &one_file());
    let variable = || tool().with_environment(environment(&[("HOUSEMARTIN_USER", &set.name)]));
    let flag: &[&str] = &["--user", &typed.name];
    let cases: [(CommandLine, &[&str], &str); 3] = [
        (tool(), flag, &typed.name),
        (variable(), &[], &set.name),
        (variable(), flag, &typed.name),
    ];

    for (command_line, options, user) in cases {
        let ran = run_apart(command_line, &typed_with_folder(&folder, "status", options)).await;

        let message = refused(&ran, "request-failed");
        assert!(
            message.contains(&format!("{user}: Not enough privileges")),
            "{message}"
        );
    }
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn the_database_comes_from_the_flag_and_else_from_the_variable() {
    let target = Target::new().await;
    let (ledger, data) = (&target.ledger, &target.data);
    let folder = folder_with("server-database", ledger, &one_file());
    let url = server_url();
    let missing = format!("{data}_missing");
    let variable = || tool().with_environment(environment(&[("HOUSEMARTIN_DATABASE", &missing)]));
    let flag: &[&str] = &["--database", &missing];

    for (command_line, options) in [(tool(), flag), (variable(), &[])] {
        let ran = run_apart(command_line, &typed_with_folder(&folder, "status", options)).await;

        let message = refused(&ran, "server-not-answering");
        assert!(
            message.contains(&format!("Database {missing} does not exist")),
            "{message}"
        );
    }

    let flag = ["--database", data];
    let ran = run_apart(variable(), &typed_with_folder(&folder, "status", &flag)).await;

    let text = pending_text(&url, ledger).replace(
        "ledger database",
        &format!("database: {data}\nledger database"),
    );
    printed(&ran, &text);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn the_password_comes_from_the_variable() {
    let target = Target::new().await;
    let ledger = &target.ledger;
    target.up(&one_file()).await;
    let user = DatabaseUser::with_password(&target, PASSWORD).await;
    target
        .execute(&format!("GRANT SELECT ON {ledger}.* TO {}", user.name))
        .await;
    let folder = folder_with("server-password", ledger, &one_file());
    let url = server_url();
    let arguments = typed_with_folder(&folder, "status", &["--user", &user.name]);
    let password =
        |word: &str| tool().with_environment(environment(&[("HOUSEMARTIN_PASSWORD", word)]));

    let ran = run_apart(password(PASSWORD), &arguments).await;
    printed(&ran, &applied_text(&url, ledger));

    for command_line in [tool(), password("another-word")] {
        let ran = run_apart(command_line, &arguments).await;

        let message = refused(&ran, "server-not-answering");
        assert!(message.contains("Authentication failed"), "{message}");
    }
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn ask_password_asks_on_the_terminal_and_the_variable_is_not_read() {
    let target = Target::new().await;
    let ledger = &target.ledger;
    target.up(&one_file()).await;
    let user = DatabaseUser::with_password(&target, PASSWORD).await;
    target
        .execute(&format!("GRANT SELECT ON {ledger}.* TO {}", user.name))
        .await;
    let folder = folder_with("server-asked", ledger, &one_file());
    let url = server_url();
    let person = Terminal {
        is_interactive: || true,
        ask: no_shown_question,
        ask_hidden: |question| {
            let expected = format!("Password for {}: ", server_url());
            if question == expected {
                Ok(PASSWORD.to_owned())
            } else {
                Err(std::io::Error::other(question.to_owned()))
            }
        },
    };
    let command_line = tool()
        .with_environment(environment(&[("HOUSEMARTIN_PASSWORD", "another-word")]))
        .with_terminal(person);
    let options = ["--user", &user.name, "--ask-password"];

    let ran = run_apart(
        command_line,
        &typed_with_folder(&folder, "status", &options),
    )
    .await;

    printed(&ran, &applied_text(&url, ledger));
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn an_https_address_is_spoken_to_over_tls() {
    let address = format!("https://{}/", crate::server::address());

    let ran = run_apart(program(), &["status", "--url", &address]).await;

    let message = refused(&ran, "server-not-answering");
    assert!(message.contains("received corrupt message"), "{message}");
}

/// Checks that the command ended with this kind of error, with nothing on standard output, and
/// gives what it wrote on standard error.
#[track_caller]
fn refused<'a>(ran: &'a Ran, kind: &str) -> &'a str {
    assert_eq!(ran.status, ExitCode::FAILURE, "{}", ran.out);
    assert_eq!(ran.out, "");
    assert!(
        ran.err.starts_with(&format!("error ({kind}): ")),
        "{}",
        ran.err
    );
    &ran.err
}

#[test]
fn ask_password_is_refused_when_standard_input_is_not_a_terminal() {
    let ran = run(
        &program(),
        &["status", "--url", "http://127.0.0.1:1/", "--ask-password"],
    );

    let message = refused(&ran, "not-a-terminal");
    assert!(message.contains("HOUSEMARTIN_PASSWORD"), "{message}");
}

#[test]
fn without_a_flag_or_a_variable_the_address_is_the_default() {
    // The question fails with its own text, so it shows the address, and no request is sent.
    let asks = Terminal {
        is_interactive: || true,
        ask: no_shown_question,
        ask_hidden: |question| Err(std::io::Error::other(question.to_owned())),
    };

    let ran = run(
        &program().with_terminal(asks),
        &["status", "--ask-password"],
    );

    let message = refused(&ran, "password-not-read");
    assert!(
        message.ends_with("Password for http://localhost:8123: \n"),
        "{message}"
    );
}

#[test]
fn an_address_that_holds_a_user_name_or_a_password_is_refused() {
    let refuses = |ran: Ran, address: &str| {
        let message = refused(&ran, "credentials-in-address");
        for option in ["--user", "HOUSEMARTIN_PASSWORD", "--ask-password"] {
            assert!(message.contains(option), "{address}: {message}");
        }
        assert!(!message.contains("a-word"), "{address}: {message}");
    };

    for address in [
        "http://someone@127.0.0.1:1/",
        "http://someone:a-word@127.0.0.1:1/",
        "someone:a-word@127.0.0.1:1",
        "http:/someone:a-word@127.0.0.1:1/",
        "someone:a-word#x@127.0.0.1:1",
        "http://127.0.0.1:1/?user=someone",
        "http://127.0.0.1:1/?password=a-word",
        "http://127.0.0.1:1/?p%61ssword=a-word",
        "http://127.0.0.1:1/?%70%61%73%73%77%6f%72%64=a-word",
        "http://127.0.0.1:1/?passw%6Frd=a-word",
        "http://127.0.0.1:1/?%75ser=someone",
        "http://127.0.0.1:1/?PASSWORD=a-word",
        "http://127.0.0.1:1/?Password=a-word",
        "http://127.0.0.1:1/?%55SER=someone",
    ] {
        refuses(run(&program(), &["status", "--url", address]), address);
    }

    let address = "http://someone:a-word@127.0.0.1:1/";
    let command_line = program().with_environment(environment(&[("HOUSEMARTIN_URL", address)]));
    refuses(run(&command_line, &["status"]), address);

    // Another name in the query is not a credential, so the command goes on to the server.
    let address = format!("http://127.0.0.1:{}/?note=a", free_port());
    refused(
        &run(&program(), &["status", "--url", &address]),
        "server-not-answering",
    );
}

#[test]
fn a_name_in_the_query_that_is_not_user_or_password_goes_on_to_the_server() {
    for query in [
        "pass+word=a-word",
        "user_agent=someone",
        "%70assword2=a-word",
        "database=%75ser",
        "user%=someone",
        "%7guser=someone",
    ] {
        let address = format!("http://127.0.0.1:1/?{query}");

        let ran = run(&program(), &["status", "--url", &address]);

        // The message of the check repeats no part of the address, so this line names the row.
        assert!(
            !ran.err.contains("credentials-in-address"),
            "{address}: {}",
            ran.err
        );
        refused(&ran, "server-not-answering");
    }
}

#[test]
fn an_address_with_another_scheme_is_refused() {
    for address in ["localhost:1", "ftp://127.0.0.1:1/"] {
        let ran = run(&program(), &["status", "--url", address]);

        let message = refused(&ran, "unsupported-scheme");
        assert!(
            message.contains(&format!("`{address}`"))
                && message.contains("http://")
                && message.contains("https://"),
            "{message}"
        );
    }
}

// Only Unix lets a variable hold bytes that are not UTF-8 in this way.
#[cfg(unix)]
#[test]
fn a_variable_that_is_not_utf8_is_refused() {
    use std::collections::BTreeMap;
    use std::os::unix::ffi::OsStringExt;

    let with_address: &[&str] = &["status", "--url", "http://127.0.0.1:1/"];
    for (name, arguments) in [
        // No flag here, because a flag would win over the variable.
        ("HOUSEMARTIN_URL", &["status"][..]),
        ("HOUSEMARTIN_USER", with_address),
        ("HOUSEMARTIN_DATABASE", with_address),
        ("HOUSEMARTIN_PASSWORD", with_address),
    ] {
        let value = OsString::from_vec(vec![b'a', 0xff]);
        let variables = Environment::Given(BTreeMap::from([(name.to_owned(), value)]));

        let ran = run(&program().with_environment(variables), arguments);

        let message = refused(&ran, "variable-not-utf8");
        assert!(message.contains(&format!("`{name}`")), "{message}");
    }
}
