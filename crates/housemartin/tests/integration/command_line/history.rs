//! `history` against a real server: what it prints as text and as JSON, what `--details` adds, and
//! when it is an error.

use std::num::NonZeroU64;
use std::process::ExitCode;

use housemartin::{
    DownCommand, HistoryRow, LockHolder, Resolution, RunError, Runner, Section, StatementToResolve,
    UpCommand,
};
use serde::Deserialize;

use super::{folder_with, program_of, run_apart, server_url, tool, typed, typed_with_folder};
use crate::relay::Pause;
use crate::run::{create_the_missing_table, into_a_missing_table};
use crate::stored_row::StoredRow;
use crate::target::{DatabaseUser, LOCK_BY_HAND, Target, holder_by_hand, macro_build};

/// What `history --json` prints, as a program would read it. A key that is absent is refused, also
/// where its value may be `null`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    server: Server,
    current_database: String,
    ledger_database: String,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    revision: Option<String>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    lock: Option<LockHolder>,
    lock_guarded: bool,
    rows: Vec<Row>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Server {
    url: String,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    database: Option<String>,
}

/// A row holds only the keys of its kind, so a key that is absent is read as `None`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    seq: u64,
    at: String,
    kind: String,
    format: u16,
    user: String,
    build: String,
    label: String,
    version: u64,
    name: Option<String>,
    section: Option<String>,
    position: Option<u32>,
    query_id: Option<String>,
    missing_outcome: Option<bool>,
    checksum: Option<String>,
    ran: Option<bool>,
    elapsed_ms: Option<u32>,
    error_code: Option<u32>,
    text: Option<String>,
    message: Option<String>,
    down: Option<Vec<String>>,
}

impl Row {
    /// Compares every key with the row as the ledger stores it. The time and the query id come
    /// from the row as the runner returned it.
    fn check_json(&self, stored: &StoredRow, returned: &HistoryRow, details: bool) {
        assert_eq!(self.at, returned.at);
        assert_eq!(self.seq, stored.seq);
        assert_eq!(self.kind, stored.kind);
        assert_eq!(self.format, stored.format);
        assert_eq!(self.user, stored.user);
        assert_eq!(self.build, stored.build);
        assert_eq!(self.label, stored.label);
        let kind = stored.kind.as_str();
        let is_of_migration = kind != "unlocked";
        let is_of_statement = !stored.section.is_empty();
        let is_outcome = matches!(kind, "unknown" | "finished");
        assert_eq!(self.version, stored.version);
        assert_eq!(self.name.as_ref(), is_of_migration.then_some(&stored.name));
        assert_eq!(
            self.section.as_ref(),
            is_of_statement.then_some(&stored.section)
        );
        assert_eq!(self.position, is_of_statement.then_some(stored.position));
        assert_eq!(self.ran, (kind == "resolved").then_some(stored.ran));
        assert_eq!(self.elapsed_ms, is_outcome.then_some(stored.elapsed_ms));
        assert_eq!(
            self.error_code,
            (kind == "unknown").then_some(stored.error_code)
        );
        assert_eq!(
            self.checksum.as_ref(),
            (kind == "applied").then_some(&stored.checksum)
        );
        assert_eq!(self.query_id, returned.query_id);
        assert_eq!(
            self.missing_outcome,
            (kind == "started").then_some(stored.seq == 10)
        );
        assert_eq!(
            self.text.as_ref(),
            (details && kind == "started").then_some(&stored.text)
        );
        assert_eq!(
            self.message.as_ref(),
            (details && matches!(kind, "unknown" | "unlocked")).then_some(&stored.message)
        );
        assert_eq!(
            self.down.as_ref(),
            (details && kind == "applied").then_some(&stored.down)
        );
    }
}

/// The object that `history --json` printed: one line, and then a line end.
fn one_line(out: &str) -> &str {
    let object = out
        .strip_suffix('\n')
        .unwrap_or_else(|| panic!("no line end after the object: {out}"));
    assert!(!object.contains('\n'), "{out}");
    object
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn history_shows_every_row_and_adds_the_details_only_on_request() {
    let target = Target::new().await;
    let insert = into_a_missing_table(&target);
    let down = format!("DROP TABLE {}.missing", target.data);
    let files = [(
        "0001_first.sql",
        format!("{insert};\n-- housemartin:down\n{down};\n"),
    )];
    let (runner, held) = record_attempts(&target, &files, &down)
        .await
        .expect("record attempts and repairs");
    let folder = folder_with("history-every-row", &target.ledger, &files);
    let history = runner.history().await.expect("the ledger");
    let stored = target.rows().await;
    assert_eq!(stored.len(), 10);
    let revision = target.revision().await.to_string();
    let url = server_url();
    let ledger = &target.ledger;
    let lock_id = &held.id;
    let [at_1, at_2, at_3, at_4, at_5, at_6, at_7, at_8, at_9, at_10] =
        std::array::from_fn(|index| history.rows[index].at.as_str());
    let (elapsed_2, elapsed_5) = (stored[1].elapsed_ms, stored[4].elapsed_ms);
    let checksum = &stored[5].checksum;
    // Rows 1 to 9 are of one runner. Its build and its label are written here as a history must
    // show them: the line end and the escape character stay inside the line.
    let by = r#"user="default" build="release\none" label="x\nforged\u{1b}""#;
    let late = macro_build();
    for details in [false, true] {
        let options = if details { &["--details"][..] } else { &[] };
        let human = run_apart(tool(), &typed_with_folder(&folder, "history", options)).await;
        assert_eq!(human.status, ExitCode::SUCCESS, "{}", human.err);
        let only_with_details = |added: String| if details { added } else { String::new() };
        let text_1 = only_with_details(format!(" text={:?}", stored[0].text));
        let message_2 = only_with_details(format!(" message={:?}", stored[1].message));
        let text_4 = only_with_details(format!(" text={:?}", stored[3].text));
        let down_6 = only_with_details(format!(" down={:?}", stored[5].down));
        let message_9 = only_with_details(format!(" message={:?}", stored[8].message));
        let text_10 = only_with_details(format!(" text={:?}", stored[9].text));
        let expected = format!(
            "server: {url:?}\n\
             current database: \"default\"\n\
             ledger database: {ledger:?}\n\
             ledger revision: {revision}\n\
             lock: user \"someone\" since \"2026-01-02 03:04:05.006\" UTC, build \"another 1.0\", label \"late run\", lock ID {lock_id:?}\n\
             lock guarded: false\n\
             Lock, guard and rows are read separately. A request may still be running. Check status and the target before resolving.\n\
             seq=1 {at_1:?} UTC started format=1 {by} version=1 name=\"first\" section=\"up\" position=1 query_id=\"{ledger}-1\"{text_1}\n\
             seq=2 {at_2:?} UTC unknown format=1 {by} version=1 name=\"first\" section=\"up\" position=1 elapsed_ms={elapsed_2} error_code=60{message_2}\n\
             seq=3 {at_3:?} UTC resolved format=1 {by} version=1 name=\"first\" section=\"up\" position=1 ran=false\n\
             seq=4 {at_4:?} UTC started format=1 {by} version=1 name=\"first\" section=\"up\" position=1 query_id=\"{ledger}-4\"{text_4}\n\
             seq=5 {at_5:?} UTC finished format=1 {by} version=1 name=\"first\" section=\"up\" position=1 elapsed_ms={elapsed_5}\n\
             seq=6 {at_6:?} UTC applied format=1 {by} version=1 name=\"first\" checksum={checksum:?}{down_6}\n\
             seq=7 {at_7:?} UTC resolved format=1 {by} version=1 name=\"first\" section=\"down\" position=1 ran=true\n\
             seq=8 {at_8:?} UTC reverted format=1 {by} version=1 name=\"first\"\n\
             seq=9 {at_9:?} UTC unlocked format=1 {by} version=0{message_9}\n\
             seq=10 {at_10:?} UTC started format=1 user=\"default\" build={late:?} label=\"\" version=1 name=\"first\" section=\"up\" position=1 query_id=\"{ledger}-10\" no recorded outcome{text_10}\n"
        );
        assert_eq!(human.out, expected);

        let arguments = typed("history", &[options, &["--json"]].concat());
        let json = run_apart(program_of(target.source(&[])), &arguments).await;
        assert_eq!(json.status, ExitCode::SUCCESS, "{}", json.err);
        let object = one_line(&json.out);
        // A key whose value is `null` is read as an absent key, so the line itself is searched.
        for key in ["text", "message", "down"] {
            assert_eq!(object.contains(&format!("\"{key}\":")), details);
        }
        let report: Report = serde_json::from_str(object).expect("a typed report");
        assert_eq!(report.server.url, url);
        assert!(report.server.database.is_none());
        assert_eq!(report.current_database, "default");
        assert_eq!(report.ledger_database, target.ledger);
        assert_eq!(report.revision, Some(revision.clone()));
        assert_eq!(report.lock, Some(held.clone()));
        assert!(!report.lock_guarded);
        assert_eq!(report.rows.len(), stored.len());
        for (index, shown) in report.rows.iter().enumerate() {
            shown.check_json(&stored[index], &history.rows[index], details);
        }
    }
    assert_eq!(target.rows().await, stored);

    // No runner writes `refused` or `adopted` yet, and the format names the keys of both. On this
    // disposable ledger, the `unknown` row and the `applied` row get those kinds and keep every
    // other column.
    target
        .execute(&format!(
            "ALTER TABLE {ledger}.ledger UPDATE kind = if(seq = 2, 'refused', 'adopted') \
             WHERE seq IN (2, 6) SETTINGS mutations_sync = 2"
        ))
        .await;
    let arguments = typed("history", &["--json", "--details"]);
    let json = run_apart(program_of(target.source(&[])), &arguments).await;
    let report: Report = serde_json::from_str(one_line(&json.out)).expect("a typed report");
    assert_eq!(report.rows[0].missing_outcome, Some(false));
    assert_eq!(report.rows[1].kind, "refused");
    assert_eq!(report.rows[1].error_code, Some(60));
    assert_eq!(report.rows[1].message.as_ref(), Some(&stored[1].message));
    assert_eq!(report.rows[5].kind, "adopted");
    assert_eq!(report.rows[5].down.as_ref(), Some(&stored[5].down));
    assert_eq!(report.rows[5].checksum.as_ref(), Some(&stored[5].checksum));
}

/// Leaves ten rows, with every kind that a runner writes, and a lock: a statement that fails and
/// is resolved, an up, a down after a resolve, an unlock, and a start whose answer is lost.
async fn record_attempts(
    target: &Target,
    files: &[(&str, String)],
    down: &str,
) -> Result<(Runner, LockHolder), RunError> {
    // The line end and the escape character try to start a new line in the text of a history.
    let runner = Runner::new(target.client.clone(), target.source(files), "release\none")
        .with_label("x\nforged\u{1b}");
    assert!(matches!(
        runner.up(UpCommand::All).await,
        Err(RunError::StatementFailed { .. })
    ));
    let resolve = async |section, answer| {
        runner
            .resolve(
                StatementToResolve {
                    version: 1,
                    section,
                    position: 1,
                },
                answer,
                target.revision().await,
            )
            .await
    };
    resolve(Section::Up, Resolution::NotRun).await?;
    create_the_missing_table(target).await;
    runner.up(UpCommand::All).await?;
    target.execute(down).await;
    resolve(Section::Down, Resolution::Ran).await?;
    runner.down(DownCommand::Count(NonZeroU64::MIN)).await?;
    target.lock_by_hand(LOCK_BY_HAND).await;
    runner.unlock(&holder_by_hand()).await?;
    let lost =
        Pause::LoseEveryAnswer(|body| body.contains("started") || body.ends_with("WHERE seq = 10"))
            .during(
                async |client| {
                    housemartin::runner!(client, target.source(files))
                        .up(UpCommand::All)
                        .await
                },
                async || {},
            )
            .await;
    assert!(matches!(lost, Err(RunError::RequestFailed { .. })));
    let mut held = holder_by_hand();
    held.label = "late run".into();
    let comment = serde_json::to_string(&held)
        .unwrap_or_else(|error| panic!("cannot write the lock comment: {error}"));
    target.lock_by_hand(&comment).await;
    Ok((runner, held))
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_target_with_no_ledger_has_an_empty_history() {
    let target = Target::new().await;
    let (ledger, data) = (&target.ledger, &target.data);
    let folder = folder_with("history-no-ledger", ledger, &[]);
    let url = server_url();
    let options = ["--database", data];
    let human = run_apart(tool(), &typed_with_folder(&folder, "history", &options)).await;
    assert_eq!(human.status, ExitCode::SUCCESS, "{}", human.err);
    let expected = format!(
        "server: {url:?}\n\
         requested database: {data:?}\n\
         current database: {data:?}\n\
         ledger database: {ledger:?}\n\
         ledger revision: unavailable\n\
         lock: none\n\
         lock guarded: false\n\
         Lock, guard and rows are read separately. A request may still be running. Check status and the target before resolving.\n"
    );
    assert_eq!(human.out, expected);

    let options = ["--database", data, "--json"];
    let json = run_apart(tool(), &typed_with_folder(&folder, "history", &options)).await;
    assert_eq!(json.status, ExitCode::SUCCESS, "{}", json.err);
    let report: Report = serde_json::from_str(one_line(&json.out)).expect("a typed report");
    assert_eq!(report.server.url, url);
    assert_eq!(report.server.database.as_ref(), Some(data));
    assert_eq!(&report.current_database, data);
    assert_eq!(&report.ledger_database, ledger);
    assert!(report.revision.is_none());
    assert!(report.lock.is_none());
    assert!(!report.lock_guarded);
    assert!(report.rows.is_empty());
    assert!(!target.has_database(ledger).await);
}

#[tokio::test]
#[ignore = "needs a ClickHouse server"]
async fn a_history_that_cannot_be_read_is_an_error_and_prints_nothing() {
    let target = Target::new().await;
    let ledger = &target.ledger;
    target.up(&super::two_tables(&target)).await;
    let account = DatabaseUser::new(&target).await;
    let name = &account.name;
    target
        .execute(&format!(
            "GRANT SELECT(seq, kind, format, version, name, section, position, text, checksum, \
             down, ran) ON {ledger}.ledger TO {name}"
        ))
        .await;
    let runner = housemartin::runner!(target.client.clone().with_user(name), target.source(&[]));
    runner
        .status()
        .await
        .expect("a status needs only the columns that a rule reads");
    for options in [&["--user", name][..], &["--user", name, "--json"]] {
        let result = run_apart(program_of(target.source(&[])), &typed("history", options)).await;
        assert_eq!(result.status, ExitCode::FAILURE, "{}", result.out);
        assert_eq!(result.out, "");
        assert!(
            result.err.starts_with("error (request-failed):") && result.err.contains("Code: 497"),
            "{}",
            result.err
        );
    }
}
