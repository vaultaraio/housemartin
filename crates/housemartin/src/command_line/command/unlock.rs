//! `unlock` clears the lock that a dead run left. It cannot check that no run is alive, so it shows
//! the lock, and a person must answer `yes` or name the lock by its time.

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
    let Some(holder) = status.lock_holder() else {
        return Err(RunError::NotLocked {
            database: status.ledger_database().to_owned(),
        }
        .into());
    };
    let since = &holder.since;
    let shown = format!(
        "{}\n\
         make sure that no run is alive: unlock cannot check it, and clearing the lock of a live \
         run can leave a ledger that every later run refuses\n",
        lock_text(holder),
    );
    write_result(out, format_args!("{shown}"))?;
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
    let action = format!("clear the lock held since {since} UTC");
    let option = format!("--since \"{since}\"");
    command_line.confirm(&server, &action, &option, arguments.since.is_some())?;
    // The runner compares all four values that were read, so it refuses a lock that no longer has
    // them.
    wait_for(runner.unlock(holder))??;
    write_result(
        out,
        format_args!("cleared the lock; the ledger holds a row `unlocked` for it\n"),
    )
}
