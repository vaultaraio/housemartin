//! The user, the database and the password: where each comes from, and that a variable that is
//! not UTF-8 is refused, for all four variables.

use std::ffi::OsString;

use housemartin::__private::{CommandLine, Environment, Terminal};

use super::{one_file, pending_text, printed, refused};
use crate::command_line::{
    environment, folder_with, no_shown_question, program, run, run_apart, server_url, tool,
    typed_with_folder,
};
use crate::target::{DatabaseUser, Target};

/// The password of the database users of these tests, on a throwaway server.
const PASSWORD: &str = "a-test-password";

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

#[test]
fn ask_password_is_refused_when_standard_input_is_not_a_terminal() {
    let ran = run(
        &program(),
        &["status", "--url", "http://127.0.0.1:1/", "--ask-password"],
    );

    let message = refused(&ran, "not-a-terminal");
    assert!(message.contains("HOUSEMARTIN_PASSWORD"), "{message}");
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
