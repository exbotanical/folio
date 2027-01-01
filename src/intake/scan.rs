//! The scan of inbox folders: every file of a supported format that is not recorded yet becomes
//! a pending intake entry.

use std::path::{Path, PathBuf};

use walkdir::WalkDir;

use super::{Intake, IntakeError};
use crate::core::model::intake::{IntakeEntry, IntakeId, IntakeOrigin, IntakeStatus};
use crate::formats::{Registry, digest};
use crate::store;

/// A file of a supported format that a scan found.
struct Found {
    path: String,
    sha256: String,
}

/// Records each file under `roots`, or each root that is a file, as a pending entry, skipping
/// hidden files and folders, files of no supported format, files whose path is not UTF-8, and
/// files that are already recorded by path or SHA-256. Returns the new entries in the order
/// found.
///
/// # Errors
///
/// Returns [`IntakeError::Io`] when a folder or file cannot be read, and [`IntakeError::Store`]
/// when a query fails.
pub async fn scan(intake: &Intake, roots: &[PathBuf]) -> Result<Vec<IntakeId>, IntakeError> {
    let roots = roots.to_vec();
    let formats = intake.formats.clone();
    let found = tokio::task::spawn_blocking(move || find(&formats, &roots)).await??;
    let mut created = Vec::new();
    for file in found {
        if store::intake::is_recorded(&intake.pool, &file.path, &file.sha256).await? {
            continue;
        }
        let entry = IntakeEntry {
            origin: IntakeOrigin::Inbox {
                path: file.path,
                sha256: file.sha256,
            },
            status: IntakeStatus::Pending,
            proposal: None,
            error: None,
        };
        created.push(store::intake::create(&intake.pool, &entry).await?);
    }
    Ok(created)
}

fn find(formats: &Registry, roots: &[PathBuf]) -> Result<Vec<Found>, IntakeError> {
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

fn supported(formats: &Registry, path: &Path) -> Result<Option<Found>, IntakeError> {
    if formats
        .detect(path)
        .map_err(IntakeError::format(path))?
        .is_none()
    {
        return Ok(None);
    }
    let Some(text) = path.to_str() else {
        return Ok(None);
    };
    Ok(Some(Found {
        path: text.to_owned(),
        sha256: digest::sha256(path).map_err(IntakeError::io(path))?,
    }))
}
