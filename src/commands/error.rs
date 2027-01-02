use std::io;
use std::net::SocketAddr;
use std::path::PathBuf;

use crate::core::config::ConfigError;
use crate::core::paths::NoHome;
use crate::intake::IntakeError;
use crate::retitle::RetitleError;
use crate::sources::SourceError;
use crate::store;

/// Every failure a command reports.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    NoHome(#[from] NoHome),

    #[error("loading the configuration")]
    Config(#[from] ConfigError),

    #[error(transparent)]
    Store(#[from] store::Error),

    #[error("creating the directory {path}")]
    CreateDir { path: PathBuf, source: io::Error },

    #[error("writing {path}")]
    Write { path: PathBuf, source: io::Error },

    #[error("reading {path}")]
    Read { path: PathBuf, source: io::Error },

    #[error("writing to standard output")]
    Stdout(#[source] io::Error),

    #[error("{failed} of the checks failed")]
    Unhealthy { failed: usize },

    #[error(transparent)]
    Intake(#[from] IntakeError),

    #[error(transparent)]
    Sources(#[from] SourceError),

    #[error("listening on {addr}")]
    Bind { addr: SocketAddr, source: io::Error },

    #[error("serving HTTP")]
    Serve(#[source] io::Error),

    #[error("reading the password")]
    Password(#[source] io::Error),

    #[error("the {what} is empty or has a colon, which the kosync protocol does not accept")]
    InvalidAccount { what: &'static str },

    #[error("serializing the OpenAPI document")]
    OpenApi(#[source] serde_json::Error),

    #[error(transparent)]
    Retitle(#[from] RetitleError),
}
