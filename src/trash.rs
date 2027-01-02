//! The desktop Trash of the machine that folio runs on, where deleted archive files and blocked
//! inbox files go so that a person can restore them.

use std::fmt::Debug;
use std::path::PathBuf;

/// A file that could not be moved to the Trash.
#[derive(Debug, thiserror::Error)]
#[error("moving {path} to the Trash")]
pub struct TrashError {
    pub path: PathBuf,
    pub source: Box<dyn std::error::Error + Send + Sync>,
}

/// Moves files to a Trash from which they can be restored.
pub trait Trash: Debug + Send + Sync {
    /// Moves each file in order, stopping at the first that fails.
    ///
    /// # Errors
    ///
    /// Returns the [`TrashError`] of the first file that was not moved; the files before it are
    /// in the Trash.
    fn trash(&self, paths: &[PathBuf]) -> Result<(), TrashError>;
}

/// The Trash of the freedesktop.org Trash specification: the home Trash under `XDG_DATA_HOME`,
/// or the Trash folder at the top of the file's own mount.
#[derive(Debug, Clone, Copy, Default)]
pub struct DesktopTrash;

impl Trash for DesktopTrash {
    fn trash(&self, paths: &[PathBuf]) -> Result<(), TrashError> {
        for path in paths {
            trash::delete(path).map_err(|source| TrashError {
                path: path.clone(),
                source: Box::new(source),
            })?;
        }
        Ok(())
    }
}
