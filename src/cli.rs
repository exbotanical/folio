use std::io;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use crate::commands::error::{Error, report};
use crate::commands::{self, Context};

#[derive(Debug, Parser)]
#[command(version, about)]
struct Cli {
    /// The configuration file, in place of folio/config.toml in the configuration directory
    #[arg(long, global = true, value_name = "PATH")]
    config: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Writes the default configuration unless it exists, and creates the archive root and the
    /// database
    Init,
    /// Checks the configuration, the archive root, and the database
    Doctor,
    /// Prints the configured user fields
    Fields,
    /// Works with the subject tree and the form vocabulary
    Genres {
        #[command(subcommand)]
        command: GenresCommand,
    },
}

#[derive(Debug, Subcommand)]
enum GenresCommand {
    /// Re-evaluates the genre rules for every work from its stored classifications
    Apply,
}

/// Parses the arguments and runs the command. Errors print to standard error with their causes
/// and exit with status 1; usage errors exit with status 2.
pub async fn run() -> ExitCode {
    let cli = Cli::parse();
    match execute(cli).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("folio: {}", report(&error));
            ExitCode::FAILURE
        }
    }
}

async fn execute(cli: Cli) -> Result<(), Error> {
    let context = Context::new(cli.config.as_deref())?;
    let mut out = io::stdout();
    match cli.command {
        Command::Init => commands::init::run(&context, &mut out).await,
        Command::Doctor => commands::doctor::run(&context, &mut out).await,
        Command::Fields => commands::fields::run(&context, &mut out),
        Command::Genres {
            command: GenresCommand::Apply,
        } => commands::genres::apply(&context, &mut out).await,
    }
}
