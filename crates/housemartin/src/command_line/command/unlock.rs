//! `unlock` clears the lock that a dead run left. It cannot check that no run is alive, so it shows
//! the lock, and a person must answer `yes` or name the lock by its ID.

use std::io::Write;

use super::server::wait_for;
use super::text::{lock_text, server_text};
use crate::command_line::CommandLine;
use crate::command_line::arguments::UnlockArguments;
use crate::command_line::error::{CommandLineError, write_result};
use crate::{RunError, Source};

pub(super) fn unlock(
    command_line: &CommandLine,
    arguments: &UnlockArguments,
    source: &Source,
    out: &mut dyn Write,
) -> Result<(), CommandLineError> {
    let (server, runner) = command_line.runner(&arguments.server, source.clone())?;
    let runner = runner.with_label(arguments.label.clone().unwrap_or_default());
    let status = wait_for(runner.status())??;
    write_result(out, format_args!("{}", server_text(&server)))?;
    if status.is_guarded() {
        return Err(RunError::LockGuarded {
            database: status.ledger_database().to_owned(),
        }
        .into());
    }
    let Some(holder) = status.lock_holder() else {
        return Err(RunError::NotLocked {
            database: status.ledger_database().to_owned(),
        }
        .into());
    };
    let since = &holder.since;
    let shown = format!(
        "{}\n\
         make sure that no run is alive and all requests have ended. Unlock cannot check this. \
         Clearing the lock of a live run stops that run, and a statement that it has sent goes on\n",
        lock_text(holder),
    );
    write_result(out, format_args!("{shown}"))?;
    let id = &holder.id;
    if id.is_empty() {
        return Err(RunError::LockNotIdentified {
            database: status.ledger_database().to_owned(),
        }
        .into());
    }
    if let Some(named) = &arguments.lock_id
        && named != id
    {
        return Err(RunError::LockDiffers {
            database: status.ledger_database().to_owned(),
            holder: Box::new(holder.clone()),
        }
        .into());
    }
    // Every text shows the time with ` UTC` after it, so the time is taken in that form too.
    if let Some(named) = &arguments.since
        && named != since
        && named.strip_suffix(" UTC") != Some(since.as_str())
    {
        return Err(CommandLineError::SinceDiffers {
            named: named.clone(),
            held: since.clone(),
        });
    }
    let action = format!("clear the lock {id} held since {since} UTC");
    let option = format!("--lock-id {id}");
    command_line.confirm(&server, &action, &option, arguments.lock_id.is_some())?;
    wait_for(runner.unlock(holder))??;
    write_result(
        out,
        format_args!("cleared the lock; the ledger holds a row `unlocked` for it\n"),
    )
}
