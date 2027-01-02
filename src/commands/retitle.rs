use std::io::Write;

use super::Context;
use super::error::Error;
use crate::retitle::{apply, plan_all};
use crate::store::{self, subjects};

/// Prints each change that the current title, translation, and genre rules make to the archived
/// works, one line per value, and with `apply_changes` applies each work's changes and renames
/// its files. A failure stops at the work it occurs in, whose rows and files stay unchanged; the
/// works before it keep their changes.
///
/// # Errors
///
/// Returns [`Error::Config`] when the configuration does not load, [`Error::Store`] when the
/// database is missing or a query fails, [`Error::Retitle`] when a work's changes fail, and
/// [`Error::Stdout`] when writing fails.
pub async fn run(
    context: &Context,
    apply_changes: bool,
    out: &mut impl Write,
) -> Result<(), Error> {
    let config = context.config()?;
    let pool = store::open(&config.archive.database, false).await?;
    subjects::sync(&pool, &config.genres).await?;
    let plans = plan_all(&pool, &config).await?;
    let mut changes = 0;
    for plan in &plans {
        for change in &plan.changes {
            writeln!(out, "{change}").map_err(Error::Stdout)?;
        }
        changes += plan.changes.len();
        if apply_changes {
            apply(&pool, &config, plan).await?;
        }
    }
    pool.close().await;
    let verb = if apply_changes {
        "applied"
    } else {
        "to apply with --apply"
    };
    writeln!(out, "{} works, {changes} changes {verb}", plans.len()).map_err(Error::Stdout)
}
