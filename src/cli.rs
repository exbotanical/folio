use std::io;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use crate::commands::error::Error;
use crate::commands::{self, Context};
use crate::core::report::report;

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
    /// Checks the configuration, the archive root, the database, and that the archive's files
    /// match their records
    Doctor,
    /// Records the given files, and the files in the given folders, as an inbox, identifies each
    /// new one, and prints its proposal
    Import {
        /// The files and folders to record
        #[arg(required = true, value_name = "PATH")]
        paths: Vec<PathBuf>,
        /// Applies each proposal whose top candidate scores at or above `intake.apply_threshold`
        #[arg(long)]
        apply: bool,
    },
    /// Serves the manager app, the API, OPDS, and `KOReader` sync, and the capture app, on the
    /// configured listeners
    Serve {
        /// The port of the manager app's listener, in place of the port of `server.ui`; the
        /// address stays that of `server.ui`
        #[arg(long, value_name = "PORT")]
        port: Option<u16>,
    },
    /// Manages the `KOReader` sync accounts
    Kosync {
        #[command(subcommand)]
        command: KosyncCommand,
    },
    /// Prints the `OpenAPI` document of the API
    Openapi,
    /// Prints the configured user fields
    Fields,
    /// Re-evaluates every archived work's titles, original title, translation status, form,
    /// and rule subjects from its stored values and classifications, and prints each change
    Retitle {
        /// Applies the changes and renames each changed work's files to their standard names
        #[arg(long)]
        apply: bool,
    },
    /// Works with the subject tree and the form vocabulary
    Genres {
        #[command(subcommand)]
        command: GenresCommand,
    },
}

#[derive(Debug, Subcommand)]
enum KosyncCommand {
    /// Adds an account; the password is read from the terminal, or from the first line of
    /// standard input
    AddUser {
        /// The account's username
        name: String,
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
        Command::Import { paths, apply } => {
            commands::import::run(&context, &paths, apply, &mut out).await
        }
        Command::Serve { port } => commands::serve::run(&context, port, &mut out).await,
        Command::Kosync {
            command: KosyncCommand::AddUser { name },
        } => commands::kosync::add_user(&context, &name, &mut out).await,
        Command::Openapi => commands::openapi::run(&mut out),
        Command::Fields => commands::fields::run(&context, &mut out),
        Command::Retitle { apply } => commands::retitle::run(&context, apply, &mut out).await,
        Command::Genres {
            command: GenresCommand::Apply,
        } => commands::genres::apply(&context, &mut out).await,
    }
}
