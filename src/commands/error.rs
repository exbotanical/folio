use std::io;
use std::path::PathBuf;

use crate::core::config::ConfigError;
use crate::core::paths::NoHome;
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

    #[error("writing to standard output")]
    Stdout(#[source] io::Error),

    #[error("{failed} of the checks failed")]
    Unhealthy { failed: usize },
}

/// Joins the error and each of its sources with `: `.
pub fn report(error: &dyn std::error::Error) -> String {
    let mut message = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        message.push_str(": ");
        message.push_str(&cause.to_string());
        source = cause.source();
    }
    message
}
