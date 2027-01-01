use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

use super::Context;
use super::error::Error;
use crate::core::config::Config;
use crate::store;
use crate::store::subjects;

/// Writes the default configuration file unless one exists, then creates the archive root and
/// the database and stores the configured subject tree.
///
/// # Errors
///
/// Returns [`Error::Write`] or [`Error::CreateDir`] when a file or directory cannot be created,
/// [`Error::Config`] when the kept configuration does not load, and [`Error::Store`] when the
/// database does not open.
pub async fn run(context: &Context, out: &mut impl Write) -> Result<(), Error> {
    let path = &context.config_path;
    let action = if write_new(path, &Config::default_file(&context.dirs)?)? {
        "wrote"
    } else {
        "kept"
    };
    writeln!(out, "{action} {}", path.display()).map_err(Error::Stdout)?;
    let config = context.config()?;
    create_dir(&config.archive.root)?;
    if let Some(parent) = config.archive.database.parent() {
        create_dir(parent)?;
    }
    let pool = store::open(&config.archive.database, true).await?;
    subjects::sync(&pool, &config.genres).await?;
    pool.close().await;
    writeln!(out, "database {}", config.archive.database.display()).map_err(Error::Stdout)
}

/// Writes `text` to a new file at `path`, and returns false when the file exists.
fn write_new(path: &Path, text: &str) -> Result<bool, Error> {
    let write_error = |source| Error::Write {
        path: path.to_owned(),
        source,
    };
    if let Some(parent) = path.parent() {
        create_dir(parent)?;
    }
    match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(mut file) => file
            .write_all(text.as_bytes())
            .map_err(write_error)
            .map(|()| true),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(error) => Err(write_error(error)),
    }
}

fn create_dir(path: &Path) -> Result<(), Error> {
    fs::create_dir_all(path).map_err(|source| Error::CreateDir {
        path: path.to_owned(),
        source,
    })
}
