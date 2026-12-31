//! What the command line says after a statement failed.

use std::process::ExitCode;

use housemartin::__private::Terminal;
use housemartin::{RequestError, RunError, Section};

use super::{
    failed_statement_hint, person_who_is_not_asked, run_named, second_statement_fails, status_hint,
    url_option,
};
use crate::command_line::{program_of, ran_as, run_apart, server_url, typed};
use crate::relay::Pause;
use crate::run::create_the_missing_table;
use crate::target::Target;

/// Standard input that is not a terminal, where a question fails the test.
const NOBODY: Terminal = Terminal {
    is_interactive: || false,
    ask: |question| panic!("the test expects no question: {question}"),
    ask_hidden: |question| panic!("the test expects no question: {question}"),
};

/// The error line for the failed statement of [`second_statement_fails`], with the answer that its
/// row `unknown` in the ledger holds.
async fn failed_line(target: &Target) -> String {
    let rows = target.rows().await;
    let unknown = rows
        .iter()
        .find(|row| row.kind == "unknown")
        .unwrap_or_else(|| panic!("the ledger holds no row `unknown`"));
    let failed = RunError::StatementFailed {
        version: 1,
        name: "first".into(),
        section: Section::Up,
        position: 2,
        // The query id holds the sequence number of the row `started`.
        query_id: format!("{}-{}", target.ledger, unknown.seq - 1),
        answer: RequestError {
            error_code: unknown.error_code,
            message: unknown.message.clone(),
        },
        // The text of the error does not hold the revision.
        revision: None,
    };
    format!("error (statement-failed): {failed}\n")
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_failed_statement_gives_both_resolve_commands_and_the_first_one_lets_the_next_up_apply() {
    // An `up` can run on a terminal with nobody at it, where a question would wait forever and the
    // run would never end. So a terminal gets no question either.
    for terminal in [NOBODY, person_who_is_not_asked()] {
        let target = Target::new().await;
        let source = target.source(&second_statement_fails(&target));
        let url = server_url();
        let up = ["/opt/app/bin/trades-admin", "up", "--url", &url];
        let command_line = || program_of(source.clone()).with_terminal(terminal);

        let ran = run_named(command_line(), &up).await;

        let revision = target.revision().await.to_string();
        let hint = failed_statement_hint("trades-admin", (1, "up", 2, &revision), &url_option());
        let err = failed_line(&target).await + &hint;
        ran_as(&ran, ExitCode::FAILURE, "", &err);

        // The command is taken from the output as a person would copy it: the first one there is.
        let command = ran
            .err
            .lines()
            .map(str::trim)
            .find(|line| line.contains(" resolve --"))
            .expect("the hint holds a command");
        assert!(command.ends_with(" --not-run"), "{command}");
        // It changes a target, so it must name the server of this test and no other.
        assert!(command.contains(&format!("{} ", url_option())), "{command}");
        let words: Vec<&str> = command.split(' ').collect();

        let resolved = run_named(command_line(), &words).await;

        let out = format!(
            "server: {url}\n\
             recorded statement 2 of the up of migration 1 as not run\n\
             the next up sends the statement again\n"
        );
        ran_as(&resolved, ExitCode::SUCCESS, &out, "");

        create_the_missing_table(&target).await;
        let applied = run_named(command_line(), &up).await;

        let out = format!("server: {url}\napplied 1 first\napplied 1 migration\n");
        ran_as(&applied, ExitCode::SUCCESS, &out, "");
    }
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_lost_answer_asks_nothing_and_leads_to_status() {
    let target = Target::new().await;
    let source = target.source(&second_statement_fails(&target));
    let command_line = program_of(source).with_terminal(person_who_is_not_asked());

    let (address, ran) = Pause::LoseAnswer(|sql| sql.starts_with("INSERT INTO"))
        .during_at(
            async |address| {
                let arguments = ["up", "--url", &address];
                let ran = run_apart(command_line, &arguments).await;
                (address, ran)
            },
            async || {},
        )
        .await;

    let err =
        failed_line(&target).await + &status_hint("housemartin", &format!(" --url {address}"));
    ran_as(&ran, ExitCode::FAILURE, "", &err);
    assert!(err.contains("got no answer from the server"), "{err}");
    let nothing_resolved = ["started", "finished", "started", "unknown"];
    assert_eq!(target.kinds().await, nothing_resolved);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_ledger_with_no_uuid_asks_nothing_and_leads_to_status() {
    let target = Target::new().await;
    target.create_ordinary_ledger_database().await;
    let source = target.source(&second_statement_fails(&target));
    let command_line = program_of(source).with_terminal(person_who_is_not_asked());

    let ran = run_apart(command_line, &typed("up", &[])).await;

    let err = failed_line(&target).await + &status_hint("housemartin", &url_option());
    ran_as(&ran, ExitCode::FAILURE, "", &err);
    assert!(err.contains("failed: Code: 60."), "{err}");
}
