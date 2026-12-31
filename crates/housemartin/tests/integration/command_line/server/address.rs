//! The address of the server: where it comes from, its scheme, TLS, and what it may not hold.

use std::ffi::OsString;
use std::process::ExitCode;

use housemartin::__private::{CommandLine, Terminal};

use super::{one_file, pending_text, printed, refused};
use crate::command_line::{
    Ran, environment, folder_with, no_shown_question, program, ran_as, run, run_apart, server_url,
    tool, tool_in,
};
use crate::server::free_port;
use crate::target::Target;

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
async fn an_https_address_is_spoken_to_over_tls() {
    let address = format!("https://{}/", crate::server::address());

    let ran = run_apart(program(), &["status", "--url", &address]).await;

    let message = refused(&ran, "server-not-answering");
    assert!(message.contains("received corrupt message"), "{message}");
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
        "http://127.0.0.1:1/?max_execution_time=600&password=a-word",
        "http://127.0.0.1:1/?password=a-word&max_execution_time=600",
        "http://someone@127.0.0.1:1/?max_execution_time=600",
    ] {
        refuses(run(&program(), &["status", "--url", address]), address);
    }

    let address = "http://someone:a-word@127.0.0.1:1/";
    let command_line = program().with_environment(environment(&[("HOUSEMARTIN_URL", address)]));
    refuses(run(&command_line, &["status"]), address);

    // Another name in the query is not a credential, so the next check refuses it.
    let address = format!("http://127.0.0.1:{}/?note=a", free_port());
    refused(
        &run(&program(), &["status", "--url", &address]),
        "parameter-in-address",
    );
}

#[test]
fn a_name_in_the_query_that_is_not_user_or_password_is_no_credential() {
    for (query, kind) in [
        ("pass+word=a-word", "parameter-in-address"),
        ("user_agent=someone", "parameter-in-address"),
        ("%70assword2=a-word", "parameter-in-address"),
        ("database=%75ser", "server-not-answering"),
        ("user%=someone", "parameter-in-address"),
        ("%7guser=someone", "parameter-in-address"),
    ] {
        let address = format!("http://127.0.0.1:1/?{query}");

        let ran = run(&program(), &["status", "--url", &address]);

        // The message of the check repeats no part of the address, so this line names the row.
        assert!(
            !ran.err.contains("credentials-in-address"),
            "{address}: {}",
            ran.err
        );
        refused(&ran, kind);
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

/// The whole standard error of the refusal of an address whose query holds these names.
fn refusal(names: &str) -> String {
    format!(
        "error (parameter-in-address): the query of the address of the server holds {names}; this \
         program reads only `database`, in lowercase, from the query of an address, and sends no \
         other part of it to the server, so what is named here would have no effect; take it out \
         of the address\n"
    )
}

#[test]
fn every_command_that_needs_a_server_refuses_an_address_whose_query_holds_more_than_a_database() {
    let address = "http://127.0.0.1:1/?token=a-secret-text";
    let refusal = refusal("`token`");
    let refuses = |ran: Ran| ran_as(&ran, ExitCode::FAILURE, "", &refusal);
    // The folder holds a migration, so an `up` that is not refused has something to send.
    let folder = folder_with(
        "address-parameter",
        "hm_ledger_parameter_in_address",
        &one_file(),
    );
    let commands: [&[&str]; 6] = [
        &["status"],
        &["history"],
        &["up"],
        &["down", "1", "--yes"],
        &[
            "resolve",
            "--migration",
            "1",
            "--section",
            "up",
            "--statement",
            "1",
            "--not-run",
            "--at",
            "12345678-1234-1234-1234-123456789abc:1",
        ],
        &[
            "unlock",
            "--lock-id",
            "a",
            "--since",
            "2026-12-24 00:00:00.000",
        ],
    ];

    for command in commands {
        let arguments = [command, &["--url", address]].concat();
        refuses(tool_in(&folder.path, &arguments));
    }

    // The sample source gets `status` only, which changes nothing on a server.
    refuses(run(&program(), &["status", "--url", address]));
    let command_line = program().with_environment(environment(&[("HOUSEMARTIN_URL", address)]));
    refuses(run(&command_line, &["status"]));
}

#[test]
fn the_refusal_names_each_parameter_as_typed_in_the_order_typed_and_never_a_value() {
    let after_the_path = |query: &str| format!("http://127.0.0.1:1/?{query}");

    for (address, names) in [
        (
            after_the_path("max_execution_time=600"),
            "`max_execution_time`",
        ),
        (after_the_path("b=1&database=x&&a=2&c"), "`b`, `a`, `c`"),
        (after_the_path("DATABASE=x"), "`DATABASE`"),
        (after_the_path("m%61x=1&a=1&a=2"), "`m%61x`, `a`, `a`"),
        (
            after_the_path("data+base=x&d%61tabase2=y&=z"),
            "`data+base`, `d%61tabase2`, ``",
        ),
        // A `?` behind a `#` starts a query too, and the next `#` ends it.
        (String::from("http://127.0.0.1:1/#a?b=1#&c=2"), "`b`"),
    ] {
        let ran = run(&program(), &["status", "--url", &address]);

        ran_as(&ran, ExitCode::FAILURE, "", &refusal(names));
    }
}

#[test]
fn a_parameter_is_refused_before_the_scheme_so_the_address_is_not_printed_back() {
    for address in [
        "ftp://127.0.0.1:1/?max_execution_time=600",
        "localhost:1?max_execution_time=600",
    ] {
        let ran = run(&program(), &["status", "--url", address]);

        ran_as(
            &ran,
            ExitCode::FAILURE,
            "",
            &refusal("`max_execution_time`"),
        );
    }
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn the_database_that_an_address_names_is_in_use_unless_the_flag_or_the_variable_names_one() {
    let target = Target::new().await;
    let (ledger, data) = (&target.ledger, &target.data);
    let folder = folder_with("address-database", ledger, &one_file());
    let url = server_url();
    let missing = format!("{data}_missing");
    let status = |query: &str, options: &[&str]| {
        let mut arguments = vec![
            OsString::from("--source"),
            folder.path.clone().into_os_string(),
            "status".into(),
            "--url".into(),
            format!("{url}{query}").into(),
        ];
        arguments.extend(options.iter().map(OsString::from));
        arguments
    };
    let variable = || tool().with_environment(environment(&[("HOUSEMARTIN_DATABASE", data)]));
    let named = Some(data.as_str());
    let flag: &[&str] = &["--database", data];
    let cases: [(CommandLine, String, &[&str], Option<&str>); 10] = [
        (tool(), format!("?database={data}"), &[], named),
        (tool(), format!("?d%61tabase={data}"), &[], named),
        // Of several, the last one that is not empty is in use.
        (
            tool(),
            format!("?database={missing}&database={data}&"),
            &[],
            named,
        ),
        (tool(), format!("?&database={data}&database="), &[], named),
        // An empty value names no database.
        (tool(), String::from("?database="), &[], None),
        (tool(), String::from("?database"), &[], None),
        (tool(), String::from("?&"), &[], None),
        // The client reads nothing behind a `#`, so the server is never asked for this database.
        (tool(), format!("#?database={missing}"), &[], None),
        (tool(), format!("?database={missing}"), flag, named),
        (variable(), format!("?database={missing}"), &[], named),
    ];

    for (command_line, query, options, database) in cases {
        let ran = run_apart(command_line, &status(&query, options)).await;

        let mut text = pending_text(&format!("{url}{query}"), ledger);
        if let Some(database) = database {
            text = text.replace(
                "ledger database",
                &format!("database: {database}\nledger database"),
            );
        }
        printed(&ran, &text);
    }
}
