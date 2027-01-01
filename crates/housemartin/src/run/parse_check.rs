//! The server checks the whole plan before the runner sends any statement for execution.

use clickhouse::Client;
use housemartin_core::{ClosingRow, Plan, Section, without_data_after_values};

use super::error::RunError;
use super::request_error::RequestError;

/// A second failure must preserve the server's first refusal of the whole text.
type ParseErrors = (RequestError, Option<RequestError>);

/// An up and an adopt must also check each down before storing it in the ledger.
pub(super) async fn check(client: &Client, plan: &Plan, section: Section) -> Result<(), RunError> {
    for migration in plan.migrations() {
        let statements = migration
            .statements()
            .iter()
            .map(|statement| (section, statement.position(), statement.text()));
        let down = match migration.closing_row() {
            ClosingRow::Applied { down, .. } | ClosingRow::Adopted { down, .. } => down.as_slice(),
            ClosingRow::Reverted => &[],
        };
        let down = (1..)
            .zip(down)
            .map(|(position, text)| (Section::Down, position, text.as_str()));
        for (section, position, text) in statements.chain(down) {
            let Err((answer, answer_without_data)) = check_text(client, text).await else {
                continue;
            };
            let version = migration.version().get();
            let name = migration.name();
            let last = answer_without_data.as_ref().unwrap_or(&answer);
            if last.error_code == 0 {
                let section = section.name();
                let detail = match answer_without_data {
                    Some(second) => format!(
                        "The server refused the whole text with {answer}\nThe request without data failed with {second}"
                    ),
                    None => answer.message,
                };
                return Err(RunError::RequestFailed {
                    purpose: "complete the parse check",
                    error: RequestError {
                        error_code: 0,
                        message: format!(
                            "statement {position} of the {section} of migration {version} (`{name}`) was not sent for execution. {detail}"
                        ),
                    },
                });
            }
            return Err(RunError::StatementNotParsed {
                version,
                name: name.to_string(),
                section,
                position,
                answer,
                answer_without_data,
            });
        }
    }
    Ok(())
}

/// Data can put an `INSERT` over `max_query_size`. Check the whole text first because
/// cutting it at `VALUES` can break a statement that uses that word as a name.
async fn check_text(client: &Client, text: &str) -> Result<(), ParseErrors> {
    let Err(answer) = parse(client, text).await else {
        return Ok(());
    };
    // The client can report `BadResponse` when the reply body was lost.
    if answer.error_code == 0 {
        return Err((answer, None));
    }
    let Some(without_data) = without_data_after_values(text) else {
        return Err((answer, None));
    };
    parse(client, without_data)
        .await
        .map_err(|second| (answer, Some(second)))
}

async fn parse(client: &Client, text: &str) -> Result<(), RequestError> {
    client
        .query_raw(&format!("EXPLAIN AST {text}"))
        .execute()
        .await
        .map_err(RequestError::from)
}
