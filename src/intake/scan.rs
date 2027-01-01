//! The scan of inbox folders: every file of a supported format that is not recorded yet becomes
//! a pending intake entry.

use std::path::{Path, PathBuf};

use walkdir::WalkDir;

use super::{Intake, IntakeError};
use crate::core::model::intake::{IntakeEntry, IntakeId, IntakeOrigin, IntakeStatus};
use crate::formats::{Registry, digest};
use crate::store;

/// Records each file under `roots`, or each root that is a file, as a pending entry, skipping
/// hidden files and folders, files of no supported format, files whose path is not UTF-8, and
/// files that are already recorded by path or SHA-256. A file whose path an open entry has is
/// not read. One scan runs at a time. Returns the new entries in the order found.
///
/// # Errors
///
/// Returns [`IntakeError::Io`] when a folder or file cannot be read, and [`IntakeError::Store`]
/// when a query fails.
pub async fn scan(intake: &Intake, roots: &[PathBuf]) -> Result<Vec<IntakeId>, IntakeError> {
    let _scanning = intake.scanning.lock().await;
    let roots = roots.to_vec();
    let formats = intake.formats.clone();
    let found = tokio::task::spawn_blocking(move || find(&formats, &roots)).await??;
    let mut created = Vec::new();
    for path in found {
        if store::intake::has_open_path(&intake.pool, &path).await? {
            continue;
        }
        let hashed = path.clone();
        let sha256 = tokio::task::spawn_blocking(move || digest::sha256(Path::new(&hashed)))
            .await?
            .map_err(IntakeError::io(&path))?;
        if store::intake::is_recorded(&intake.pool, &path, &sha256).await? {
            continue;
        }
        let entry = IntakeEntry {
            origin: IntakeOrigin::Inbox { path, sha256 },
            status: IntakeStatus::Pending,
            proposal: None,
            error: None,
        };
        created.push(store::intake::create(&intake.pool, &entry).await?);
    }
    Ok(created)
}

/// The UTF-8 paths of the files of a supported format under `roots`, in order.
fn find(formats: &Registry, roots: &[PathBuf]) -> Result<Vec<String>, IntakeError> {
    let mut found = Vec::new();
    for root in roots {
        let root = std::path::absolute(root).map_err(IntakeError::io(root))?;
        let walk = WalkDir::new(&root)
            .sort_by_file_name()
            .into_iter()
            .filter_entry(|entry| entry.depth() == 0 || !entry.is_hidden());
        for entry in walk {
            let entry = entry.map_err(|error| IntakeError::Io {
                path: error.path().unwrap_or(&root).to_owned(),
                source: error.into(),
            })?;
            if entry.file_type().is_file() {
                found.extend(supported(formats, entry.path())?);
            }
        }
    }
    Ok(found)
}

fn supported(formats: &Registry, path: &Path) -> Result<Option<String>, IntakeError> {
    if formats
        .detect(path)
        .map_err(IntakeError::format(path))?
        .is_none()
    {
        return Ok(None);
    }
    Ok(path.to_str().map(ToOwned::to_owned))
}
