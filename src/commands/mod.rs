//! One module per CLI command.

pub mod doctor;
pub mod error;
pub mod fields;
pub mod genres;
pub mod init;

use std::path::{Path, PathBuf};

use crate::commands::error::Error;
use crate::core::config::Config;
use crate::core::paths::Dirs;

/// The directories and the configuration file that every command reads.
#[derive(Debug, Clone)]
pub struct Context {
    pub dirs: Dirs,
    pub config_path: PathBuf,
}

impl Context {
    /// Reads the directories from the environment; `config` replaces the default file.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NoHome`] when `HOME` is unset, empty, or not UTF-8.
    pub fn new(config: Option<&Path>) -> Result<Self, Error> {
        let dirs = Dirs::from_env()?;
        let config_path = config.map_or_else(|| dirs.config_file(), Path::to_path_buf);
        Ok(Self { dirs, config_path })
    }

    /// # Errors
    ///
    /// Returns [`Error::Config`] when the file cannot be read or does not define a configuration.
    pub fn config(&self) -> Result<Config, Error> {
        Ok(Config::load(&self.config_path, &self.dirs)?)
    }
}
