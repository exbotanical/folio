//! One module per CLI command.

pub mod doctor;
pub mod error;
pub mod fields;
pub mod genres;
pub mod import;
pub mod init;
pub mod kosync;
pub mod openapi;
pub mod retitle;
pub mod serve;

use std::path::{Path, PathBuf};

use crate::commands::error::Error;
use crate::core::config::Config;
use crate::core::paths::Dirs;
use crate::formats::Registry;
use crate::intake::{Intake, Services};
use crate::sources::{Endpoints, Sources};
use crate::store::{self, subjects};

/// The directories, the configuration file, and the source endpoints that every command reads.
#[derive(Debug, Clone)]
pub struct Context {
    pub dirs: Dirs,
    pub config_path: PathBuf,
    pub endpoints: Endpoints,
    /// The programs that the checks run and the Trash.
    pub services: Services,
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
        Ok(Self {
            dirs,
            config_path,
            endpoints: Endpoints::default(),
            services: Services::system(),
        })
    }

    /// # Errors
    ///
    /// Returns [`Error::Config`] when the file cannot be read or does not define a configuration.
    pub fn config(&self) -> Result<Config, Error> {
        Ok(Config::load(&self.config_path, &self.dirs)?)
    }

    /// Opens the database, stores the configured subject tree, and builds the enabled sources.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Config`] when the configuration does not load, [`Error::Store`] when the
    /// database is missing or a write fails, and [`Error::Sources`] when the HTTP client cannot
    /// be built.
    pub async fn intake(&self) -> Result<Intake, Error> {
        let config = self.config()?;
        let pool = store::open(&config.archive.database, false).await?;
        subjects::sync(&pool, &config.genres).await?;
        let sources = Sources::new(&config.sources, &self.endpoints)?;
        Ok(Intake::new(
            pool,
            config,
            sources,
            Registry::default(),
            self.services.clone(),
        ))
    }
}
