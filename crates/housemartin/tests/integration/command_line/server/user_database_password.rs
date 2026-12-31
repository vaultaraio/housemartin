//! The user, the database and the password: where each comes from, and that a variable that is
//! not UTF-8 is refused, for each variable that the command line reads.

use std::ffi::OsString;
use std::process::ExitCode;

use housemartin::__private::{CommandLine, Environment, Terminal};

use super::{one_file, pending_text, printed, refused};
use crate::command_line::{
    environment, folder_with, no_shown_question, program, run, run_apart, server_url, tool,
    typed_with_folder,
};
use crate::target::{DatabaseUser, Target, revision_of};

/// The password of the database users of these tests, on a throwaway server.
const PASSWORD: &str = "a-test-password";

/// The text of a status of a target on which the one file is applied.
fn applied_text(url: &str, ledger: &str, revision: &str) -> String {
    format!(
        "server: {url}\n\
         ledger database: {ledger}\n\
         ledger revision: {revision}\n\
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
async fn a_ledger_cannot_follow_a_change_of_database() {
    let target = Target::new().await;
    let other = Target::new().await;
    let (ledger, original, switched) = (&target.ledger, &target.data, &other.data);
    let sql = "CREATE TABLE trades (id UInt64) ENGINE = MergeTree ORDER BY id;\n\
               -- housemartin:down\nDROP TABLE trades;\n";
    let folder = folder_with(
        "database-switch",
        ledger,
        &[("0001_trades.sql", sql.into())],
    );
    let arguments = |command, options: &[&str]| typed_with_folder(&folder, command, options);
    let up = run_apart(tool(), &arguments("up", &["--database", original])).await;
    assert_eq!(up.status, ExitCode::SUCCESS, "{}", up.err);
    let rows = target.rows().await;
    let switched_up = run_apart(
        tool(),
        &arguments("up", &["--to", "1", "--database", switched]),
    )
    .await;
    assert!(!other.has_table(switched, "trades").await);
    other
        .execute(&format!(
            "CREATE TABLE {switched}.trades (id UInt64) ENGINE = Memory"
        ))
        .await;

    let user = DatabaseUser::new(&target).await;
    target
        .execute(&format!("GRANT SELECT ON {ledger}.* TO {}", user.name))
        .await;
    target
        .execute(&format!(
            "ALTER USER {} DEFAULT DATABASE {switched}",
            user.name
        ))
        .await;
    let variable = tool().with_environment(environment(&[("HOUSEMARTIN_DATABASE", switched)]));
    let url = format!("{}?database={switched}", server_url());
    let by_url = [
        "--source".as_ref(),
        folder.path.as_os_str(),
        "down".as_ref(),
        "1".as_ref(),
        "--yes".as_ref(),
        "--url".as_ref(),
        url.as_ref(),
    ];
    let switched_down = run_apart(tool(), &by_url).await;
    assert!(
        other.has_table(switched, "trades").await,
        "{}{}",
        switched_up.out,
        switched_down.out
    );
    let client = target.client.clone().with_database(original);
    let revision = revision_of(&housemartin::runner!(client, target.source(&[])))
        .await
        .to_string();
    let resolve = arguments(
        "resolve",
        &[
            "--database",
            switched,
            "--migration",
            "1",
            "--section",
            "down",
            "--statement",
            "1",
            "--at",
            &revision,
            "--ran",
        ],
    );
    for ran in [
        switched_up,
        switched_down,
        run_apart(tool(), &resolve).await,
        run_apart(variable, &arguments("up", &["--dry-run"])).await,
        run_apart(tool(), &arguments("status", &["--user", &user.name])).await,
    ] {
        let message = refused(&ran, "database-differs");
        for name in [ledger, original, switched] {
            assert!(message.contains(&format!("{name:?}")), "{message}");
        }
    }
    assert_eq!(target.rows().await, rows);
    assert!(!target.has_lock().await);
    assert!(target.has_table(original, "trades").await);
    let down = run_apart(
        tool(),
        &arguments("down", &["1", "--yes", "--database", original]),
    )
    .await;
    assert_eq!(down.status, ExitCode::SUCCESS, "{}", down.err);
    assert!(!target.has_table(original, "trades").await);
    assert!(other.has_table(switched, "trades").await);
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
    printed(
        &ran,
        &applied_text(&url, ledger, &target.revision().await.to_string()),
    );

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

    printed(
        &ran,
        &applied_text(&url, ledger, &target.revision().await.to_string()),
    );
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
        ("HOUSEMARTIN_CLUSTER", with_address),
    ] {
        let value = OsString::from_vec(vec![b'a', 0xff]);
        let variables = Environment::Given(BTreeMap::from([(name.to_owned(), value)]));

        let ran = run(&program().with_environment(variables), arguments);

        let message = refused(&ran, "variable-not-utf8");
        assert!(message.contains(&format!("`{name}`")), "{message}");
    }
}
