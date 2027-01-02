//! The scans of the inbox patterns and of given paths: every file of a supported format, and
//! every audiobook folder, that is not recorded yet becomes a pending intake entry.

use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use walkdir::WalkDir;

use super::settle::Observations;
use super::{Intake, IntakeError, inbox};
use crate::core::config;
use crate::core::model::intake::{IntakeEntry, IntakeId, IntakeOrigin, IntakeStatus};
use crate::core::pattern::PathPattern;
use crate::formats::{Registry, digest};
use crate::store;

/// Records each file that the `intake.inbox` patterns name, and each folder of audio files that
/// the `intake.audiobooks` patterns name, that `intake.ignore` does not cover as a pending entry,
/// once its size and modification time, or those of every file and folder in a folder, have
/// stayed unchanged for `intake.settle_seconds`. A folder that holds a partial download is not
/// settled, and the files in a named folder are not recorded on their own. It skips hidden names,
/// the names of partial downloads, files of no supported format, folders without audio files,
/// paths that are not UTF-8, and files and folders that are already recorded by path or SHA-256.
/// One scan runs at a time. Returns the new entries in path order.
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

/// Records each file under `roots`, or each root that is a file, as a pending entry, and each
/// root or folder under one that an `intake.audiobooks` pattern matches and that holds audio
/// files as one audiobook, whose files are not recorded on their own. It skips hidden files and
/// folders, files of no supported format, paths that are not UTF-8, and files and folders that
/// are already recorded by path or SHA-256. One scan runs at a time. Returns the new entries in
/// the order found.
///
/// # Errors
///
/// Returns [`IntakeError::Io`] when a folder or file cannot be read, and [`IntakeError::Store`]
/// when a query fails.
pub async fn scan(intake: &Intake, roots: &[PathBuf]) -> Result<Vec<IntakeId>, IntakeError> {
    let _scanning = intake.scanning.lock().await;
    let roots = roots.to_vec();
    let formats = intake.formats.clone();
    let audiobooks = intake.config.intake.audiobooks.clone();
    let found = tokio::task::spawn_blocking(move || find(&formats, &audiobooks, &roots)).await??;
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
        let sha256 =
            tokio::task::spawn_blocking(move || digest::content_sha256(Path::new(&hashed)))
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

/// The files that the inbox patterns name, outside the folders that the audiobook patterns name,
/// and those folders, whose size and modification time have settled, in path order. A file or
/// folder that disappears before it is read is left out.
fn settled_files(
    settings: &config::Intake,
    seen: &mut Observations,
) -> Result<Vec<PathBuf>, IntakeError> {
    let unreadable = |(path, source)| IntakeError::Io { path, source };
    let folders = inbox::folders(&settings.audiobooks, &settings.ignore).map_err(unreadable)?;
    let mut paths = inbox::files(&settings.inbox, &settings.ignore).map_err(unreadable)?;
    paths.retain(|file| !folders.iter().any(|folder| file.starts_with(folder)));
    paths.extend(folders);
    seen.retain(|path| paths.contains(path));
    let now = SystemTime::now();
    let mut settled = Vec::new();
    for path in paths {
        let Some((size, modified)) = state(&path)? else {
            continue;
        };
        if seen.settled(&path, size, modified, now, settings.settle) {
            settled.push(path);
        }
    }
    Ok(settled)
}

/// The size and modification time of a file; of a folder, the total size of its files and the
/// latest modification time of its files and folders, itself included. `None` for a path that
/// is gone, or a folder that holds a partial download.
fn state(path: &Path) -> Result<Option<(u64, SystemTime)>, IntakeError> {
    let mut size = 0;
    let mut latest = SystemTime::UNIX_EPOCH;
    for entry in WalkDir::new(path) {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error)
                if error.io_error().map(io::Error::kind) == Some(io::ErrorKind::NotFound) =>
            {
                return Ok(None);
            }
            Err(error) => {
                return Err(IntakeError::Io {
                    path: error.path().unwrap_or(path).to_owned(),
                    source: error.into(),
                });
            }
        };
        if entry.depth() > 0 && inbox::is_partial(entry.file_name()) {
            return Ok(None);
        }
        let metadata = entry.metadata().map_err(|error| IntakeError::Io {
            path: entry.path().to_owned(),
            source: error.into(),
        })?;
        if metadata.is_file() {
            size += metadata.len();
        }
        let modified = metadata.modified().map_err(IntakeError::io(entry.path()))?;
        latest = latest.max(modified);
    }
    Ok(Some((size, latest)))
}

/// The UTF-8 paths of the files of a supported format under `roots`, in order.
/// The UTF-8 paths of the files of a supported format under `roots`, and of the folders that an
/// `audiobooks` pattern matches and that hold audio files, in order.
fn find(
    formats: &Registry,
    audiobooks: &[PathPattern],
    roots: &[PathBuf],
) -> Result<Vec<String>, IntakeError> {
    let mut found = Vec::new();
    for root in roots {
        let root = std::path::absolute(root).map_err(IntakeError::io(root))?;
        let mut walk = WalkDir::new(&root)
            .sort_by_file_name()
            .into_iter()
            .filter_entry(|entry| entry.depth() == 0 || !entry.is_hidden());
        while let Some(entry) = walk.next() {
            let entry = entry.map_err(|error| IntakeError::Io {
                path: error.path().unwrap_or(&root).to_owned(),
                source: error.into(),
            })?;
            let kind = entry.file_type();
            let named = || {
                audiobooks
                    .iter()
                    .any(|pattern| pattern.is_match(entry.path()))
            };
            if kind.is_dir() && named() {
                if let Some(path) = supported(formats, entry.path())? {
                    found.push(path);
                    walk.skip_current_dir();
                }
            } else if kind.is_file() {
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

#[cfg(test)]
mod tests {
    use std::fs::{self, File};
    use std::time::Duration;

    use super::*;

    fn at(seconds: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000 + seconds)
    }

    /// A folder whose files and folders were all last modified at `at(0)`, except `late`, which
    /// was modified at `at(60)`.
    fn folder(dir: &Path, files: &[(&str, &str)], late: Option<&str>) -> PathBuf {
        let book = dir.join("book");
        for (relative, content) in files {
            let path = book.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        for entry in WalkDir::new(&book).contents_first(true) {
            let entry = entry.unwrap();
            let modified = if Some(entry.path()) == late.map(|late| book.join(late)).as_deref() {
                at(60)
            } else {
                at(0)
            };
            File::open(entry.path())
                .unwrap()
                .set_modified(modified)
                .unwrap();
        }
        book
    }

    #[test]
    fn a_folder_state_totals_its_files_and_takes_the_latest_modification() {
        type Case<'a> = (
            &'a [(&'a str, &'a str)],
            Option<&'a str>,
            Option<(u64, SystemTime)>,
        );
        let tracks = [("01.mp3", "one"), ("CD2/01.mp3", "two!")];
        let partial = [("01.mp3", "one"), ("CD2/02.mp3.part", "tw")];
        let cases: [Case; 4] = [
            (&tracks, None, Some((7, at(0)))),
            (&tracks, Some("CD2/01.mp3"), Some((7, at(60)))),
            (&tracks, Some("CD2"), Some((7, at(60)))),
            (&partial, None, None),
        ];
        for (files, late, expected) in cases {
            let dir = tempfile::tempdir().unwrap();
            let book = folder(dir.path(), files, late);
            assert_eq!(state(&book).unwrap(), expected, "{files:?} {late:?}");
        }
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(state(&dir.path().join("missing")).unwrap(), None);
    }
}
