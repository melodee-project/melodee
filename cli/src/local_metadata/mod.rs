//! Local-only metadata diagnostics. These commands never construct a server
//! client, resolve credentials, query PostgreSQL or initiate ingestion.

use std::path::PathBuf;

use clap::{Args, Subcommand};

use crate::error::{CliError, Result};
use crate::{Cli, Command, Outcome};

mod directory;
mod io;
mod reporting;
mod sidecar;

pub(crate) use directory::{
    GenerateArgs, InspectArgs, ScanArgs, ValidateArgs, generate, inspect, scan, validate,
};

/// Metadata inspection commands that use only explicitly supplied local input.
#[derive(Subcommand, Debug)]
pub enum MetadataCommand {
    /// Diagnose one sidecar without building or contacting a server.
    ParseSidecar(ParseSidecarArgs),
    /// Inspect the registered parser inventory.
    Parsers {
        #[command(subcommand)]
        command: ParsersCommand,
    },
    /// Explain one release directory using the shared resolver.
    Inspect(InspectArgs),
    /// Emit the normalized v2 metadata document for one directory.
    Generate(GenerateArgs),
    /// Validate legacy or explicit v2 metadata syntax and semantics.
    Validate(ValidateArgs),
    /// Survey a bounded directory tree and report unsupported files.
    Scan(ScanArgs),
}

/// Options for one-file diagnosis.
#[derive(Args, Debug, Clone)]
pub struct ParseSidecarArgs {
    /// Sidecar file. No adjacent file is read in this mode.
    pub file: PathBuf,
    /// Include candidate selection, rejected parsers and bounded detail.
    #[arg(long)]
    pub verbose: bool,
    /// Include the actual decision trace recorded during detection and parsing.
    #[arg(long)]
    pub explain: bool,
    /// Force a registered parser for diagnosis; normal selection is still shown.
    #[arg(long, value_name = "ID")]
    pub parser: Option<String>,
    /// Emit only the validated normalized metadata contribution.
    #[arg(long)]
    pub show_metadata: bool,
    /// Write the selected report or document to a new safe file.
    #[arg(long, value_name = "FILE")]
    pub out: Option<PathBuf>,
    /// Treat PARTIAL as a failing outcome.
    #[arg(long)]
    pub strict: bool,
}

#[derive(Subcommand, Debug)]
pub enum ParsersCommand {
    /// List registered parsers and their supported evidence.
    List,
    /// Explain one registered parser.
    Show { id: String },
}

/// Execute a local metadata command. Server-oriented global options are
/// rejected because these commands deliberately have no server context.
pub(crate) fn execute(cli: &Cli) -> Result<Outcome> {
    reject_server_options(cli)?;
    if let Some(path) = &cli.parse_sidecar {
        if cli.command.is_some() {
            return Err(CliError::usage(
                "--parse-sidecar cannot be combined with another command",
            ));
        }
        return sidecar::run(
            cli,
            ParseSidecarArgs {
                file: path.clone(),
                verbose: false,
                explain: false,
                parser: None,
                show_metadata: false,
                out: None,
                strict: false,
            },
        );
    }
    let Some(Command::Metadata { command }) = &cli.command else {
        return Err(CliError::usage(
            "a local metadata command is required; use `melodee metadata --help`",
        ));
    };
    match command {
        MetadataCommand::ParseSidecar(args) => sidecar::run(cli, args.clone()),
        MetadataCommand::Parsers { command } => sidecar::parsers(cli, command),
        MetadataCommand::Inspect(args) => inspect(cli, args),
        MetadataCommand::Generate(args) => generate(cli, args),
        MetadataCommand::Validate(args) => validate(cli, args),
        MetadataCommand::Scan(args) => scan(cli, args),
    }
}

fn reject_server_options(cli: &Cli) -> Result<()> {
    if cli.profile.is_some()
        || cli.server.is_some()
        || cli.token_file.is_some()
        || cli.allow_http
        || cli.ca_file.is_some()
        || cli.config.is_some()
    {
        return Err(CliError::usage(
            "local metadata commands do not use profiles, server URLs, credentials, TLS options or configuration",
        ));
    }
    Ok(())
}
