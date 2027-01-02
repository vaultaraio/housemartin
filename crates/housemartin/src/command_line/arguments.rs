//! The one place that reads what a person typed: the commands, their options and their help.

use std::ffi::OsString;
use std::num::NonZeroU64;
use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

use crate::{DownCommand, UpCommand};

/// The source folder of the standalone tool when `--source` is not typed.
pub(super) const DEFAULT_SOURCE: &str = "migrations";

// The help texts are attributes and not doc comments, so that an edit of a comment cannot change
// what a person reads.

#[derive(Debug, Parser)]
#[command(
    version,
    disable_help_subcommand = true,
    arg_required_else_help = true,
    about = "Schema migrations for ClickHouse"
)]
pub(super) struct ToolArguments {
    #[arg(
        long,
        value_name = "FOLDER",
        default_value = DEFAULT_SOURCE,
        global = true,
        help = "The folder that holds the migration files"
    )]
    pub(super) source: PathBuf,
    #[command(subcommand)]
    pub(super) command: ToolCommand,
}

#[derive(Debug, Subcommand)]
pub(super) enum ToolCommand {
    #[command(about = "Write the next migration file into the source folder and print its path")]
    New {
        #[arg(help = "What the migration does, such as \"add trades table\"")]
        name: String,
    },
    #[command(flatten)]
    Shared(SharedCommand),
}

#[derive(Debug, Parser)]
#[command(
    version,
    disable_help_subcommand = true,
    arg_required_else_help = true,
    about = "Schema migrations for ClickHouse"
)]
pub(super) struct ProgramArguments {
    #[command(subcommand)]
    pub(super) command: SharedCommand,
}

#[derive(Debug, Subcommand)]
pub(super) enum SharedCommand {
    #[command(about = "Say whether the source is sound, without a server")]
    Check,
    #[command(about = "Show what is applied, what is pending and who holds the lock")]
    Status(StatusArguments),
    #[command(about = "Read recorded attempts and outcomes without changing the target")]
    History(HistoryArguments),
    #[command(about = "Apply the pending migrations")]
    Up(UpArguments),
    #[command(about = "Revert applied migrations, after it shows its plan and asks")]
    Down(DownArguments),
    #[command(about = "Record migrations as applied without running them, after it asks")]
    Adopt(AdoptArguments),
    #[command(
        about = "Record that a statement ran or did not run, after a person checked the target"
    )]
    Resolve(ResolveArguments),
    #[command(about = "Clear the lock that a dead run left, after it shows the lock and asks")]
    Unlock(UnlockArguments),
    #[command(about = "Mark the target as disposable, after it asks, or as protected")]
    Mark(MarkArguments),
    #[command(about = "Revert all migrations and apply them again, on a disposable target only")]
    Rebuild(RebuildArguments),
}

#[derive(Debug, Args)]
pub(super) struct StatusArguments {
    #[command(flatten)]
    pub(super) server: ServerOptions,
    #[arg(long, help = "Print one JSON object in place of the text")]
    pub(super) json: bool,
}

#[derive(Debug, Args)]
pub(super) struct HistoryArguments {
    #[command(flatten)]
    pub(super) server: ServerOptions,
    #[arg(long, help = "Print one JSON object in place of the text")]
    pub(super) json: bool,
    #[arg(
        long,
        help = "Include SQL, stored down statements and messages that may contain sensitive data"
    )]
    pub(super) details: bool,
}

#[derive(Debug, Args)]
pub(super) struct UpArguments {
    #[command(flatten)]
    pub(super) server: ServerOptions,
    #[arg(
        long,
        value_name = "VERSION",
        help = "Stop at this version, the version included"
    )]
    pub(super) to: Option<u64>,
    #[arg(long, help = "Print what would be sent, and change nothing")]
    pub(super) dry_run: bool,
    #[arg(
        long,
        value_name = "TEXT",
        help = "A text of your own for every row of this run in the ledger, stored as given"
    )]
    pub(super) label: Option<String>,
}

impl UpArguments {
    pub(super) fn command(&self) -> UpCommand {
        self.to.map_or(UpCommand::All, UpCommand::To)
    }
}

#[derive(Debug, Args)]
pub(super) struct DownArguments {
    #[command(flatten)]
    pub(super) server: ServerOptions,
    #[arg(
        value_name = "COUNT",
        required_unless_present = "to",
        conflicts_with = "to",
        help = "How many migrations to revert, the highest versions first; give this or --to"
    )]
    pub(super) count: Option<NonZeroU64>,
    #[arg(
        long,
        value_name = "VERSION",
        help = "Revert every migration above this version; 0 reverts everything"
    )]
    pub(super) to: Option<u64>,
    #[arg(long, help = "Print what would be sent, and change nothing")]
    pub(super) dry_run: bool,
    #[arg(long, help = "Do not ask before the migrations are reverted")]
    pub(super) yes: bool,
    #[arg(
        long,
        value_name = "TEXT",
        help = "A text of your own for every row of this run in the ledger, stored as given"
    )]
    pub(super) label: Option<String>,
}

impl DownArguments {
    #[expect(
        clippy::expect_used,
        reason = "the parser takes exactly one of the count and `--to`, and a default could revert everything"
    )]
    pub(super) fn command(&self) -> DownCommand {
        let count = self.count.map(DownCommand::Count);
        count
            .xor(self.to.map(DownCommand::To))
            .expect("the parser takes exactly one of the count and `--to`")
    }
}

#[derive(Debug, Args)]
pub(super) struct AdoptArguments {
    #[command(flatten)]
    pub(super) server: ServerOptions,
    #[arg(
        long,
        value_name = "VERSION",
        help = "Record up to this version, the version included"
    )]
    pub(super) to: u64,
    #[arg(long, help = "Print what would be recorded, and change nothing")]
    pub(super) dry_run: bool,
    #[arg(long, help = "Do not ask before the migrations are recorded")]
    pub(super) yes: bool,
    #[arg(
        long,
        value_name = "TEXT",
        help = "A text of your own for every row of this run in the ledger, stored as given"
    )]
    pub(super) label: Option<String>,
}

#[derive(Debug, Args)]
pub(super) struct RebuildArguments {
    #[command(flatten)]
    pub(super) server: ServerOptions,
    #[arg(
        long,
        value_name = "TEXT",
        help = "A text of your own for every row of this run in the ledger, stored as given"
    )]
    pub(super) label: Option<String>,
}

/// The options of every command that needs a server.
#[derive(Debug, Args)]
pub(super) struct ServerOptions {
    #[arg(
        long,
        value_name = "ADDRESS",
        help = "The address of the server [variable: HOUSEMARTIN_URL] [default: http://localhost:8123]"
    )]
    pub(super) url: Option<String>,
    #[arg(
        long,
        value_name = "NAME",
        help = "The database user [variable: HOUSEMARTIN_USER]"
    )]
    pub(super) user: Option<String>,
    #[arg(
        long,
        value_name = "NAME",
        help = "The database that the connection uses [variable: HOUSEMARTIN_DATABASE]"
    )]
    pub(super) database: Option<String>,
    #[arg(
        long,
        value_name = "NAME",
        help = "The cluster that shares one ledger and one lock [variable: HOUSEMARTIN_CLUSTER]"
    )]
    pub(super) cluster: Option<String>,
    #[arg(
        long,
        help = "Ask for the password on the terminal; without it the password is the variable HOUSEMARTIN_PASSWORD"
    )]
    pub(super) ask_password: bool,
}

/// Reads the arguments of the standalone tool.
pub(super) fn parse_tool(arguments: Vec<OsString>) -> Result<ToolArguments, clap::Error> {
    ToolArguments::try_parse_from(arguments)
}

/// Reads the arguments of a program with a built-in source.
pub(super) fn parse_program(arguments: Vec<OsString>) -> Result<ProgramArguments, clap::Error> {
    ProgramArguments::try_parse_from(arguments)
}

#[derive(Debug, Args)]
pub(super) struct ResolveArguments {
    // The end of the range is written out, because without it the parser's message for a wrong
    // version reads as if the largest number were refused.
    #[arg(
        long,
        value_name = "VERSION",
        value_parser = clap::value_parser!(u64).range(1..=u64::MAX),
        help = "The version of the migration that holds the statement"
    )]
    pub(super) migration: u64,
    #[arg(
        long,
        value_enum,
        value_name = "SECTION",
        help = "The section of the statement"
    )]
    pub(super) section: TypedSection,
    #[arg(
        long,
        value_name = "POSITION",
        value_parser = clap::value_parser!(u32).range(1..),
        help = "The position of the statement in its section, counted from 1"
    )]
    pub(super) statement: u32,
    #[arg(
        long,
        value_name = "UUID:LAST",
        help = "The ledger revision, from status or from the hint under a failed statement"
    )]
    pub(super) at: crate::LedgerRevision,
    #[command(flatten)]
    pub(super) resolution: ResolutionFlags,
    #[arg(
        long,
        value_name = "TEXT",
        help = "A text of your own for every row of this run in the ledger, stored as given"
    )]
    pub(super) label: Option<String>,
    #[command(flatten)]
    pub(super) server: ServerOptions,
}

/// A section as a person types it. The core has a `Section` too, but the parser cannot read it,
/// because the core does not depend on the parser.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(super) enum TypedSection {
    Up,
    Down,
}

/// The two flags of a resolution. The parser takes exactly one of them, so there is no default.
#[derive(Debug, Args)]
#[group(required = true, multiple = false)]
pub(super) struct ResolutionFlags {
    #[arg(
        long,
        help = "Record that the statement ran: the next up or down leaves it out"
    )]
    pub(super) ran: bool,
    #[arg(
        long,
        help = "Record that the statement did not run: the next up or down sends it again"
    )]
    pub(super) not_run: bool,
}

#[derive(Debug, Args)]
pub(super) struct UnlockArguments {
    #[arg(
        long,
        value_name = "TIME",
        help = "Name the lock to clear by its time, as it is shown, and do not ask"
    )]
    pub(super) since: Option<String>,
    #[arg(
        long,
        value_name = "TEXT",
        help = "A text of your own for every row of this run in the ledger, stored as given"
    )]
    pub(super) label: Option<String>,
    #[command(flatten)]
    pub(super) server: ServerOptions,
}

#[derive(Debug, Args)]
pub(super) struct MarkArguments {
    #[arg(value_enum, help = "Whether the data of the target may be destroyed")]
    pub(super) mark: TypedMark,
    #[arg(long, help = "Do not ask before the target is marked as disposable")]
    pub(super) yes: bool,
    #[arg(
        long,
        value_name = "TEXT",
        help = "A text of your own for every row of this run in the ledger, stored as given"
    )]
    pub(super) label: Option<String>,
    #[command(flatten)]
    pub(super) server: ServerOptions,
}

/// A mark as a person types it, so that the runner's `Mark` does not depend on the parser.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(super) enum TypedMark {
    Disposable,
    Protected,
}
