//! The one place that reads what a person typed: the commands, their options and their help.

use std::ffi::OsString;
use std::path::PathBuf;

use clap::{Parser, Subcommand};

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
}

/// Reads the arguments of the standalone tool.
pub(super) fn parse_tool(arguments: Vec<OsString>) -> Result<ToolArguments, clap::Error> {
    ToolArguments::try_parse_from(arguments)
}

/// Reads the arguments of a program with a built-in source.
pub(super) fn parse_program(arguments: Vec<OsString>) -> Result<ProgramArguments, clap::Error> {
    ProgramArguments::try_parse_from(arguments)
}
