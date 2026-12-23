//! The one place that reads what a person typed: the commands, their options and their help.

use std::ffi::OsString;
use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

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
        default_value = "migrations",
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
}

#[derive(Debug, Args)]
pub(super) struct StatusArguments {
    #[command(flatten)]
    pub(super) server: ServerOptions,
    #[arg(long, help = "Print one JSON object in place of the text")]
    pub(super) json: bool,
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
