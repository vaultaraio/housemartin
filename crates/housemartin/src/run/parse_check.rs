//! The parse check: before the first statement is sent, the server parses every statement of the
//! plan and runs none of them.

use clickhouse::Client;
use housemartin_core::{ClosingRow, Plan, Section, without_data_after_values};

use super::error::RunError;
use super::request_error::RequestError;

/// What the server answered to the whole text, and to the text without its data when the
/// statement holds data.
type Refusal = (RequestError, Option<RequestError>);

/// Checks every statement of the plan in `section`, and for an up the down of each migration,
/// which the run will store.
pub(super) async fn check(client: &Client, plan: &Plan, section: Section) -> Result<(), RunError> {
    for migration in plan.migrations() {
        let statements = migration
            .statements()
            .iter()
            .map(|statement| (section, statement.position(), statement.text()));
        let down = match migration.closing_row() {
            ClosingRow::Applied { down, .. } => down.as_slice(),
            ClosingRow::Reverted => &[],
        };
        let down = (1..)
            .zip(down)
            .map(|(position, text)| (Section::Down, position, text.as_str()));
        for (section, position, text) in statements.chain(down) {
            check_text(client, text)
                .await
                .map_err(
                    |(answer, answer_without_data)| RunError::StatementNotParsed {
                        version: migration.version().get(),
                        name: migration.name().to_string(),
                        section,
                        position,
                        answer,
                        answer_without_data,
                    },
                )?;
        }
    }
    Ok(())
}

/// A server refuses a text longer than its `max_query_size`, data included, so a refused `INSERT`
/// is tried once more without its data. The whole text goes first, because a cut can break a
/// statement that only uses `VALUES` as a name.
async fn check_text(client: &Client, text: &str) -> Result<(), Refusal> {
    let Err(answer) = parse(client, text).await else {
        return Ok(());
    };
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
