//! A migration is complete only after the runner writes its closing row.

use std::time::Instant;

use clickhouse::Client;
use housemartin_core::{ClosingRow, PlannedMigration, PlannedStatement, RowKind, Section};

use super::error::{RunError, StatementWithNoOutcome};
use super::ledger_writer::{LedgerWriter, NewRow, row_not_written};
use super::lock::StepError;
use super::request_error::RequestError;
use super::revision::LedgerRevision;

pub(super) fn query_id(database: &str, seq: u64) -> String {
    format!("{database}-{seq}")
}

pub(super) async fn carry_out(
    writer: &mut LedgerWriter<'_>,
    migration: &PlannedMigration,
    section: Section,
) -> Result<(), RunError> {
    for statement in migration.statements() {
        carry_out_statement(writer, migration, section, statement).await?;
    }
    close(writer, migration).await
}

/// Writes the `started` row, sends the statement once and writes its outcome. A statement is never
/// sent without that first row, and a failed one ends the run.
async fn carry_out_statement(
    writer: &mut LedgerWriter<'_>,
    migration: &PlannedMigration,
    section: Section,
    statement: &PlannedStatement,
) -> Result<(), RunError> {
    let version = migration.version().get();
    let row = |writer: &LedgerWriter<'_>, kind| NewRow {
        section: section.name().to_string(),
        position: statement.position(),
        ..writer.row(kind, version, migration.name())
    };
    let mut started = row(writer, RowKind::Started);
    started.text = statement.text().to_string();
    let seq = writer
        .write(started)
        .await
        .map_err(row_not_written("write that a statement is started"))?;
    let query_id = query_id(writer.target.ledger_database, seq);
    let sent_at = Instant::now();
    let answer = send(&writer.target.client, statement.text(), &query_id).await;
    let elapsed_ms = u32::try_from(sent_at.elapsed().as_millis()).unwrap_or(u32::MAX);
    let outcome = match &answer {
        Ok(()) => row(writer, RowKind::Finished),
        Err(failure) => NewRow {
            error_code: failure.error_code,
            message: failure.message.clone(),
            ..row(writer, RowKind::Unknown)
        },
    };
    let written = writer
        .write(NewRow {
            elapsed_ms,
            ..outcome
        })
        .await;
    let outcome_seq = match written {
        Ok(seq) => seq,
        Err(error) => {
            let name = migration.name().to_string();
            let position = statement.position();
            let answer = answer.err();
            return Err(match error {
                StepError::LockLost(lost) => lost.into_error(Some(StatementWithNoOutcome {
                    version,
                    name,
                    section,
                    position,
                    query_id,
                    answer,
                })),
                StepError::Request(error) => RunError::OutcomeNotWritten {
                    version,
                    name,
                    section,
                    position,
                    query_id,
                    answer: answer.map(Box::new),
                    error: error.into(),
                },
            });
        }
    };
    let Err(answer) = answer else {
        return Ok(());
    };
    let revision = LedgerRevision::after_row(writer.target, outcome_seq).await;
    Err(RunError::StatementFailed {
        version,
        name: migration.name().to_string(),
        section,
        position: statement.position(),
        query_id,
        answer,
        revision: revision.map(Box::new),
    })
}

/// Sends one statement in a request of its own, with no session and no time limit. The server
/// answers with no error only when the statement and its mutations are over. An answer with an
/// error can leave a mutation unfinished.
async fn send(client: &Client, text: &str, query_id: &str) -> Result<(), RequestError> {
    client
        .query_raw(text)
        .with_setting("wait_end_of_query", "1")
        .with_setting("mutations_sync", "2")
        .with_setting("async_insert", "0")
        .with_setting("query_id", query_id)
        .execute()
        .await
        .map_err(RequestError::from)
}

async fn close(
    writer: &mut LedgerWriter<'_>,
    migration: &PlannedMigration,
) -> Result<(), RunError> {
    let version = migration.version().get();
    let row = match migration.closing_row() {
        ClosingRow::Applied { checksum, down } => NewRow {
            checksum: checksum.to_string(),
            down: down.clone(),
            ..writer.row(RowKind::Applied, version, migration.name())
        },
        ClosingRow::Adopted { checksum, down } => NewRow {
            checksum: checksum.to_string(),
            down: down.clone(),
            ..writer.row(RowKind::Adopted, version, migration.name())
        },
        ClosingRow::Reverted => writer.row(RowKind::Reverted, version, migration.name()),
    };
    writer
        .write(row)
        .await
        .map_err(row_not_written("write the closing row of a migration"))?;
    Ok(())
}
