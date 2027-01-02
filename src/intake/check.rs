//! The checks of an intake entry's files, the inbox file, the files of an inbox audiobook folder,
//! or the photos of a capture, with their results kept per SHA-256 so that each content is
//! checked once.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::capture::photo_file;
use super::{Intake, IntakeError};
use crate::checks::Check;
use crate::core::model::intake::{IntakeOrigin, StoredIntakeEntry};
use crate::core::report::report;
use crate::formats::{digest, folder};
use crate::store;
use crate::store::checks::{CheckResult, Outcome};

/// How a check ended over an entry's files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CheckOutcome {
    /// Every file passed.
    Clean,
    /// The check found something in a file, which blocks the entry.
    Found,
    /// The check did not run to the end, which blocks the entry until it does.
    Error,
    /// The configuration disables the check.
    Skipped,
    /// A file has no result yet, which blocks the entry until it has one.
    Unchecked,
}

/// The result of one check over an entry's files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct EntryCheck {
    /// The check's name, such as `malware`.
    pub name: String,
    pub outcome: CheckOutcome,
    /// What the check found, such as a malware signature, or the error of its run.
    pub detail: Option<String>,
    /// The file that the finding or the error concerns: the inbox file's path, the path of a
    /// file of an inbox audiobook folder, or the stored path of a capture photo.
    pub file: Option<String>,
    /// A condition that does not block, such as old malware signatures.
    pub warning: Option<String>,
}

/// One file of an entry: its name in the queue, its path, and its SHA-256 when known.
#[derive(Debug, Clone)]
struct EntryFile {
    label: String,
    path: PathBuf,
    sha256: Option<String>,
}

/// Runs each enabled check on the entry's files that it has no clean or found result for,
/// stores the results, and returns the outcome of each check. An inbox file is checked under
/// `inbox_sha256` when it is given, such as the digest of the file as it is now, else under the
/// digest recorded when it was scanned. An entry without files has no checks.
///
/// # Errors
///
/// Returns [`IntakeError::Io`] when a photo cannot be read, and [`IntakeError::Store`] when a
/// query fails. A check that fails is stored as an error result.
pub async fn run(
    intake: &Intake,
    stored: &StoredIntakeEntry,
    inbox_sha256: Option<&str>,
) -> Result<Vec<EntryCheck>, IntakeError> {
    let files = files(intake, stored, true, inbox_sha256).await?;
    for configured in &intake.checks {
        if let Some(check) = &configured.check {
            run_check(intake, Arc::clone(check), &files).await?;
        }
    }
    summarize(intake, &files).await
}

/// The stored outcome of each check over the entry's files, running none.
///
/// # Errors
///
/// Returns [`IntakeError::Store`] when a query fails.
pub async fn status(
    intake: &Intake,
    stored: &StoredIntakeEntry,
) -> Result<Vec<EntryCheck>, IntakeError> {
    let files = files(intake, stored, false, None).await?;
    summarize(intake, &files).await
}

/// Why the checks block filing the entry: a finding, an error, or a file without a result.
#[must_use]
pub fn blocking(checks: &[EntryCheck]) -> Option<String> {
    checks.iter().find_map(|check| {
        let file = check.file.as_deref().unwrap_or_default();
        let detail = check.detail.as_deref().unwrap_or_default();
        match check.outcome {
            CheckOutcome::Found => {
                Some(format!("the {} check found {detail} in {file}", check.name))
            }
            CheckOutcome::Error => Some(format!(
                "the {} check failed on {file}: {detail}",
                check.name
            )),
            CheckOutcome::Unchecked => {
                Some(format!("the {} check has not checked {file}", check.name))
            }
            CheckOutcome::Clean | CheckOutcome::Skipped => None,
        }
    })
}

/// Whether a check found something in one of the entry's files.
#[must_use]
pub fn found(checks: &[EntryCheck]) -> bool {
    checks
        .iter()
        .any(|check| check.outcome == CheckOutcome::Found)
}

/// The SHA-256 of the entry's inbox file or folder as it is now; `None` for a capture.
///
/// # Errors
///
/// Returns [`IntakeError::Io`] when the file or folder cannot be read.
pub async fn current_sha256(stored: &StoredIntakeEntry) -> Result<Option<String>, IntakeError> {
    match &stored.entry.origin {
        IntakeOrigin::Inbox { path, .. } => Ok(Some(hash(Path::new(path)).await?)),
        IntakeOrigin::Capture { .. } => Ok(None),
    }
}

/// The SHA-256 that the entry's inbox file was scanned with; `None` for a capture.
#[must_use]
pub fn recorded_sha256(stored: &StoredIntakeEntry) -> Option<&str> {
    match &stored.entry.origin {
        IntakeOrigin::Inbox { sha256, .. } => Some(sha256),
        IntakeOrigin::Capture { .. } => None,
    }
}

/// The entry's files: the inbox file under `inbox_sha256` or its recorded digest, each file of an
/// inbox audiobook folder, or the photos of a capture. With `hashing`, the files of a folder are
/// hashed and their digests recorded, and a photo stored without a digest is hashed and the
/// digest recorded; without it, a folder's files are those last recorded, or the folder without
/// a digest when none are.
async fn files(
    intake: &Intake,
    stored: &StoredIntakeEntry,
    hashing: bool,
    inbox_sha256: Option<&str>,
) -> Result<Vec<EntryFile>, IntakeError> {
    match &stored.entry.origin {
        IntakeOrigin::Inbox { path, .. } if Path::new(path).is_dir() => {
            folder_files(intake, stored, Path::new(path), hashing).await
        }
        IntakeOrigin::Inbox { path, sha256 } => Ok(vec![EntryFile {
            label: path.clone(),
            path: PathBuf::from(path),
            sha256: Some(inbox_sha256.unwrap_or(sha256).to_owned()),
        }]),
        IntakeOrigin::Capture { .. } => {
            let folder = &intake.config.intake.captures;
            let mut files = Vec::new();
            for photo in store::intake::photo_records(&intake.pool, stored.id).await? {
                let Some((path, _)) = photo_file(folder, &photo.path) else {
                    continue;
                };
                let sha256 = match (photo.sha256, hashing) {
                    (Some(sha256), _) => Some(sha256),
                    (None, true) => {
                        let sha256 = hash(&path).await?;
                        store::intake::set_photo_sha256(
                            &intake.pool,
                            stored.id,
                            &photo.path,
                            &sha256,
                        )
                        .await?;
                        Some(sha256)
                    }
                    (None, false) => None,
                };
                files.push(EntryFile {
                    label: photo.path,
                    path,
                    sha256,
                });
            }
            Ok(files)
        }
    }
}

/// The files of the entry's audiobook folder at `folder` with their SHA-256s: hashed now and
/// recorded with `hashing`, else as last recorded.
async fn folder_files(
    intake: &Intake,
    stored: &StoredIntakeEntry,
    folder: &Path,
    hashing: bool,
) -> Result<Vec<EntryFile>, IntakeError> {
    let listing = if hashing {
        let owned = folder.to_owned();
        let listing = tokio::task::spawn_blocking(move || {
            folder::files(&owned).and_then(|files| digest::listing(&files))
        })
        .await?
        .map_err(IntakeError::io(folder))?;
        let mut conn = store::acquire(&intake.pool).await?;
        store::intake::set_folder_files(&mut conn, stored.id, &listing).await?;
        listing
    } else {
        store::intake::folder_files(&intake.pool, stored.id).await?
    };
    if listing.is_empty() {
        return Ok(vec![EntryFile {
            label: folder.to_string_lossy().into_owned(),
            path: folder.to_owned(),
            sha256: None,
        }]);
    }
    Ok(listing
        .into_iter()
        .map(|(relative, sha256)| {
            let path = folder.join(&relative);
            EntryFile {
                label: path.to_string_lossy().into_owned(),
                path,
                sha256: Some(sha256),
            }
        })
        .collect())
}

/// Runs the check on the files that have no clean or found result, and stores a result for each.
async fn run_check(
    intake: &Intake,
    check: Arc<dyn Check>,
    files: &[EntryFile],
) -> Result<(), IntakeError> {
    let mut pending = Vec::new();
    for file in files {
        let Some(sha256) = &file.sha256 else { continue };
        let result = store::checks::get(&intake.pool, sha256, check.name()).await?;
        if result.is_none_or(|result| result.outcome == Outcome::Error) {
            pending.push((file.path.clone(), sha256.clone()));
        }
    }
    if pending.is_empty() {
        return Ok(());
    }
    let paths: Vec<PathBuf> = pending.iter().map(|(path, _)| path.clone()).collect();
    let runner = Arc::clone(&check);
    let ran = tokio::task::spawn_blocking(move || runner.check(&paths)).await?;
    let results: Vec<CheckResult> = match ran {
        Ok(report) => report
            .findings
            .into_iter()
            .map(|finding| CheckResult {
                outcome: if finding.is_some() {
                    Outcome::Found
                } else {
                    Outcome::Clean
                },
                detail: finding,
                warning: report.warning.clone(),
            })
            .collect(),
        Err(error) => {
            let error = report(&error);
            tracing::warn!(check = check.name(), %error, "a file check failed");
            pending
                .iter()
                .map(|_| CheckResult {
                    outcome: Outcome::Error,
                    detail: Some(error.clone()),
                    warning: None,
                })
                .collect()
        }
    };
    for ((_, sha256), result) in pending.iter().zip(&results) {
        store::checks::record(&intake.pool, sha256, check.name(), result).await?;
    }
    Ok(())
}

/// The outcome of each configured check over the files from their stored results: a finding
/// before an error before a missing result before clean.
async fn summarize(intake: &Intake, files: &[EntryFile]) -> Result<Vec<EntryCheck>, IntakeError> {
    if files.is_empty() {
        return Ok(Vec::new());
    }
    let mut checks = Vec::new();
    for configured in &intake.checks {
        let mut summary = EntryCheck {
            name: configured.name.to_owned(),
            outcome: CheckOutcome::Clean,
            detail: None,
            file: None,
            warning: None,
        };
        if configured.check.is_none() {
            summary.outcome = CheckOutcome::Skipped;
            checks.push(summary);
            continue;
        }
        for file in files {
            let result = match &file.sha256 {
                Some(sha256) => store::checks::get(&intake.pool, sha256, configured.name).await?,
                None => None,
            };
            let (outcome, detail, warning) = match result {
                Some(result) => (
                    match result.outcome {
                        Outcome::Clean => CheckOutcome::Clean,
                        Outcome::Found => CheckOutcome::Found,
                        Outcome::Error => CheckOutcome::Error,
                    },
                    result.detail,
                    result.warning,
                ),
                None => (CheckOutcome::Unchecked, None, None),
            };
            summary.warning = summary.warning.or(warning);
            if rank(outcome) > rank(summary.outcome) {
                summary.outcome = outcome;
                summary.detail = detail;
                summary.file = Some(file.label.clone());
            }
        }
        checks.push(summary);
    }
    Ok(checks)
}

fn rank(outcome: CheckOutcome) -> u8 {
    match outcome {
        CheckOutcome::Clean | CheckOutcome::Skipped => 0,
        CheckOutcome::Unchecked => 1,
        CheckOutcome::Error => 2,
        CheckOutcome::Found => 3,
    }
}

async fn hash(path: &Path) -> Result<String, IntakeError> {
    let owned = path.to_owned();
    tokio::task::spawn_blocking(move || digest::content_sha256(&owned))
        .await?
        .map_err(IntakeError::io(path))
}
