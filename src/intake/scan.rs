//! The scans of the inbox patterns and of given paths: every file of a supported format that is
//! not recorded yet becomes a pending intake entry.

use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use walkdir::WalkDir;

use super::settle::Observations;
use super::{Intake, IntakeError, inbox};
use crate::core::config;
use crate::core::model::intake::{IntakeEntry, IntakeId, IntakeOrigin, IntakeStatus};
use crate::formats::{Registry, digest};
use crate::store;

/// Records each file that the `intake.inbox` patterns name and `intake.ignore` does not cover as
/// a pending entry, once its size and modification time have stayed unchanged for
/// `intake.settle_seconds`. It skips hidden names, the names of partial downloads, files of no
/// supported format, files whose path is not UTF-8, and files that are already recorded by path
/// or SHA-256. One scan runs at a time. Returns the new entries in path order.
///
/// # Errors
///
/// Returns [`IntakeError::Io`] when a folder or file cannot be read, and [`IntakeError::Store`]
/// when a query fails.
pub async fn scan_inbox(intake: &Intake) -> Result<Vec<IntakeId>, IntakeError> {
    let mut observations = intake.scanning.lock().await;
    let settings = intake.config.intake.clone();
    let formats = intake.formats.clone();
    let mut seen = std::mem::take(&mut *observations);
    let (seen, found) = tokio::task::spawn_blocking(move || {
        let found = settled_files(&settings, &mut seen).and_then(|files| {
            files
                .iter()
                .filter_map(|path| supported(&formats, path).transpose())
                .collect::<Result<Vec<_>, _>>()
        });
        (seen, found)
    })
    .await?;
    *observations = seen;
    record(intake, found?).await
}

/// Records each file under `roots`, or each root that is a file, as a pending entry, skipping
/// hidden files and folders, files of no supported format, files whose path is not UTF-8, and
/// files that are already recorded by path or SHA-256. One scan runs at a time. Returns the new
/// entries in the order found.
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
    record(intake, found).await
}

/// Records each of `found` as a pending entry unless it is recorded already. A file whose path
/// an open entry has is not read.
async fn record(intake: &Intake, found: Vec<String>) -> Result<Vec<IntakeId>, IntakeError> {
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

/// The files that the inbox patterns name whose size and modification time have settled. A file
/// that disappears before it is read is left out.
fn settled_files(
    settings: &config::Intake,
    seen: &mut Observations,
) -> Result<Vec<PathBuf>, IntakeError> {
    let files = inbox::files(&settings.inbox, &settings.ignore)
        .map_err(|(path, source)| IntakeError::Io { path, source })?;
    seen.retain(|path| files.contains(path));
    let now = SystemTime::now();
    let mut settled = Vec::new();
    for path in files {
        let metadata = match std::fs::metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(IntakeError::Io {
                    path,
                    source: error,
                });
            }
        };
        let modified = metadata.modified().map_err(IntakeError::io(&path))?;
        if seen.settled(&path, metadata.len(), modified, now, settings.settle) {
            settled.push(path);
        }
    }
    Ok(settled)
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
