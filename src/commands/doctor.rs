use std::io::Write;
use std::path::Path;

use super::Context;
use super::error::{Error, report};
use crate::core::config::Config;
use crate::store;

/// Checks that the configuration is valid, that the archive root exists, and that the database
/// opens and migrates, printing one line per check. Any failed check makes the command fail.
///
/// # Errors
///
/// Returns [`Error::Unhealthy`] when a check fails, and [`Error::Stdout`] when writing fails.
pub async fn run(context: &Context, out: &mut impl Write) -> Result<(), Error> {
    let mut checks = Checks { out, failed: 0 };
    let config = match Config::load(&context.config_path, &context.dirs) {
        Ok(config) => {
            checks.pass("config", &context.config_path)?;
            config
        }
        Err(error) => {
            checks.fail("config", &context.config_path, &report(&error))?;
            return Err(Error::Unhealthy {
                failed: checks.failed,
            });
        }
    };
    let root = &config.archive.root;
    if root.is_dir() {
        checks.pass("archive root", root)?;
    } else {
        checks.fail("archive root", root, "is not a directory")?;
    }
    let database = &config.archive.database;
    match store::open(database, false).await {
        Ok(pool) => {
            pool.close().await;
            checks.pass("database", database)?;
        }
        Err(error) => checks.fail("database", database, &report(&error))?,
    }
    match checks.failed {
        0 => Ok(()),
        failed => Err(Error::Unhealthy { failed }),
    }
}

struct Checks<'a, W> {
    out: &'a mut W,
    failed: usize,
}

impl<W: Write> Checks<'_, W> {
    fn pass(&mut self, check: &str, path: &Path) -> Result<(), Error> {
        writeln!(self.out, "ok    {check} {}", path.display()).map_err(Error::Stdout)
    }

    fn fail(&mut self, check: &str, path: &Path, reason: &str) -> Result<(), Error> {
        self.failed += 1;
        writeln!(self.out, "fail  {check} {}: {reason}", path.display()).map_err(Error::Stdout)
    }
}
