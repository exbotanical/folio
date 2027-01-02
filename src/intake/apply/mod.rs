//! Apply: the draft of an entry's proposal becomes catalogue rows, and an inbox file becomes a
//! file in the archive root, in one transaction. The source file is removed, and a replaced
//! archive file moved to the Trash, only after the transaction commits, so a failure before the
//! commit leaves the source, the archive, and the database unchanged.

mod archive;
mod catalogue;

pub(super) use self::catalogue::{
    contributions, edition_of, validate, validate_edition, validate_work,
};

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use self::archive::Copy;
use super::proposal::{Duplicate, Proposal};
use super::review::{decode, encode};
use super::{Intake, IntakeError, check, duplicate, entry, evaluate};
use crate::core::model::edition::EditionId;
use crate::core::model::intake::{IntakeId, IntakeOrigin, IntakeStatus};
use crate::core::model::item::{ItemId, ItemKind};
use crate::core::model::work::WorkId;
use crate::formats::{Format, WriteBlock};
use crate::store::{self, items, subjects};

/// What an apply filed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Applied {
    pub entry: IntakeId,
    pub work: WorkId,
    pub edition: EditionId,
    pub item: ItemId,
    /// The name of the file in the archive root; a physical item has none.
    pub file: Option<String>,
    /// Why the file was filed without its metadata written.
    pub write_block: Option<WriteBlock>,
    /// Whether the source file was removed after the catalogue recorded its copy.
    pub source_removed: bool,
    /// The archive file that the new file replaced, which is in the Trash.
    pub replaced: Option<String>,
}

/// An entry that apply closed as a duplicate of an archived item, leaving its file in place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Skipped {
    pub entry: IntakeId,
    pub duplicate_of: ItemId,
}

/// What an apply did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum ApplyOutcome {
    Applied(Applied),
    Skipped(Skipped),
}

/// What apply does with an inbox file of the same edition, part, and format as an archived file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DuplicateChoice {
    /// Closes the entry as a duplicate and leaves the inbox file in place.
    #[default]
    Skip,
    /// Files the new file as the archived item's file and moves the old file to the Trash.
    Replace,
    /// Files the new file as a new item.
    KeepBoth,
}

/// Whether a person reviewed the apply, with their choice for a duplicate, or folio applies it
/// on its own.
#[derive(Clone, Copy)]
enum Mode {
    Reviewed(DuplicateChoice),
    Automatic,
}

/// Applies the draft of an identified or reviewed entry whose checks pass. An inbox file is
/// copied into the archive root under its standard name with the catalogue's metadata written
/// into it, unless it is digitally signed; a capture becomes a physical item. The genre rules
/// then sort the work. An inbox file identical to an archived file is closed as its duplicate,
/// and one of the same edition, part, and format as an archived file is handled by `choice`.
///
/// # Errors
///
/// Returns [`IntakeError::NotFound`], [`IntakeError::WrongStatus`] for an entry that is pending,
/// applied, or rejected, [`IntakeError::Blocked`] when a check found something, failed, or has
/// not checked a file, [`IntakeError::InvalidDraft`] for a draft that cannot be filed,
/// [`IntakeError::Exists`] when the standard name is taken, [`IntakeError::Trash`] when a
/// replaced file is not moved to the Trash, and the errors of reading, writing, and the database.
pub async fn apply(
    intake: &Intake,
    id: IntakeId,
    choice: DuplicateChoice,
) -> Result<ApplyOutcome, IntakeError> {
    apply_entry(intake, id, Mode::Reviewed(choice)).await
}

/// Applies the draft of an entry as [`apply`] does, and records that folio applied it without a
/// person's review. An entry that duplicates an archived item is not filed: it goes to review,
/// or is closed when its file is identical to the archived one.
///
/// # Errors
///
/// Returns [`IntakeError::Duplicate`] for an entry that duplicates an archived item, and the
/// errors of [`apply`].
pub async fn apply_automatically(intake: &Intake, id: IntakeId) -> Result<Applied, IntakeError> {
    match apply_entry(intake, id, Mode::Automatic).await? {
        ApplyOutcome::Applied(applied) => Ok(applied),
        ApplyOutcome::Skipped(skipped) => Err(IntakeError::Duplicate {
            id: id.0,
            item: skipped.duplicate_of,
        }),
    }
}

async fn apply_entry(
    intake: &Intake,
    id: IntakeId,
    mode: Mode,
) -> Result<ApplyOutcome, IntakeError> {
    let stored = entry(intake, id).await?;
    let mut proposal = match (stored.entry.status, stored.entry.proposal.clone()) {
        (IntakeStatus::Identified | IntakeStatus::Review, Some(value)) => decode(id, value)?,
        (status, _) => return Err(IntakeError::WrongStatus { id: id.0, status }),
    };
    catalogue::validate(&proposal.draft, &intake.config)?;
    let (kind, source) = match &stored.entry.origin {
        IntakeOrigin::Inbox { path, .. } => (ItemKind::File, Some(PathBuf::from(path))),
        IntakeOrigin::Capture { .. } => (ItemKind::Physical, None),
    };
    if proposal.draft.item.kind != kind {
        return Err(IntakeError::invalid(
            "the item kind does not match the entry's origin",
        ));
    }
    let sha256 = check::current_sha256(&stored).await?;
    let checks = check::run(intake, &stored, sha256.as_deref()).await?;
    if let Some(reason) = check::blocking(&checks) {
        return Err(IntakeError::Blocked { id: id.0, reason });
    }
    let inspected = match &source {
        Some(path) => Some(inspect(intake, path).await?),
        None => None,
    };
    let format = inspected.map(|(format, _)| format.name());
    duplicate::annotate(intake, &mut proposal, sha256.as_deref(), format).await?;
    let filing = Filing {
        id,
        automatically: matches!(mode, Mode::Automatic),
    };
    let replacing = match (proposal.duplicate.clone(), mode) {
        (Some(duplicate), Mode::Reviewed(DuplicateChoice::Skip)) => {
            return close(
                intake,
                id,
                &proposal,
                IntakeStatus::Rejected,
                duplicate.item,
            )
            .await;
        }
        (Some(duplicate), _) if duplicate.identical => {
            return close(
                intake,
                id,
                &proposal,
                IntakeStatus::Rejected,
                duplicate.item,
            )
            .await;
        }
        (Some(duplicate), Mode::Automatic) => {
            return close(intake, id, &proposal, IntakeStatus::Review, duplicate.item).await;
        }
        (Some(duplicate), Mode::Reviewed(DuplicateChoice::Replace)) => Some(duplicate),
        (Some(_), Mode::Reviewed(DuplicateChoice::KeepBoth)) | (None, _) => None,
    };
    let applied = match (source, sha256, inspected) {
        (Some(path), Some(sha256), Some((format, write_block))) => {
            let source = Source {
                path,
                sha256,
                format,
                write_block,
                replacing,
            };
            apply_file(intake, filing, proposal, &source).await?
        }
        _ => apply_physical(intake, filing, &proposal).await?,
    };
    Ok(ApplyOutcome::Applied(applied))
}

/// Stores the proposal with the duplicate it found and `status`: rejected to close the entry,
/// or review to wait for a person's choice.
async fn close(
    intake: &Intake,
    id: IntakeId,
    proposal: &Proposal,
    status: IntakeStatus,
    duplicate_of: ItemId,
) -> Result<ApplyOutcome, IntakeError> {
    store::intake::set_state(&intake.pool, id, status, Some(&encode(id, proposal)?), None).await?;
    Ok(ApplyOutcome::Skipped(Skipped {
        entry: id,
        duplicate_of,
    }))
}

/// The entry that an apply files, and whether folio files it without a person's review.
#[derive(Clone, Copy)]
struct Filing {
    id: IntakeId,
    automatically: bool,
}

impl Filing {
    /// Marks the entry applied under `work` with the proposal as filed.
    async fn record(
        self,
        conn: &mut sqlx::SqliteConnection,
        proposal: &Proposal,
        work: WorkId,
    ) -> Result<(), IntakeError> {
        let proposal = encode(self.id, proposal)?;
        store::intake::set_state(
            &mut *conn,
            self.id,
            IntakeStatus::Applied,
            Some(&proposal),
            None,
        )
        .await?;
        store::intake::set_applied(&mut *conn, self.id, work, self.automatically).await?;
        Ok(())
    }
}

/// The inbox file that an apply files, its SHA-256 as checked, its format and the reason, if
/// any, that its metadata is not written, and the archived item whose file it replaces.
struct Source {
    path: PathBuf,
    sha256: String,
    format: &'static dyn Format,
    write_block: Option<WriteBlock>,
    replacing: Option<Duplicate>,
}

async fn apply_file(
    intake: &Intake,
    filing: Filing,
    mut proposal: Proposal,
    source: &Source,
) -> Result<Applied, IntakeError> {
    let (format, write_block) = (source.format, source.write_block);
    let root = &intake.config.archive.root;
    let mut tx = intake.pool.begin().await.map_err(store::Error::from)?;
    let filed = match &source.replacing {
        Some(duplicate) => catalogue::refile(&mut tx, &proposal.draft, &duplicate.item).await?,
        None => catalogue::file(&mut tx, &intake.config, &proposal.draft).await?,
    };
    let described = catalogue::describe(&mut tx, &filed).await?;
    let extension = format.archive_extension().unwrap_or_default();
    let name = described.file_name(&intake.config, &filed, extension);
    // A replacing file is written under a staged name, since its standard name is usually the
    // replaced file's, and takes the standard name once the replaced file is in the Trash.
    let staged = match &source.replacing {
        Some(duplicate) => {
            if name != duplicate.file && root.join(&name).exists() {
                return Err(IntakeError::Exists {
                    path: root.join(&name),
                });
            }
            let staged = format!(".folio-replace-{}", filed.item.0);
            Some(match format.archive_extension() {
                Some(extension) => format!("{staged}.{extension}"),
                None => staged,
            })
        }
        None => None,
    };
    let rule_form = evaluate::rules(&proposal.draft, &intake.config).form;
    let copy = Copy {
        source: source.path.clone(),
        root: root.clone(),
        name: staged.clone().unwrap_or_else(|| name.clone()),
        format,
        metadata: described.metadata(&intake.config, rule_form.as_ref()),
        write_block,
    };
    let target = copy.target();
    let mut file = tokio::task::spawn_blocking(move || copy.run()).await??;
    file.path.clone_from(&name);
    proposal.write_block = write_block;
    let recorded = async {
        items::set_file(&mut *tx, &filed.item, &file).await?;
        items::set_source_sha256(&mut *tx, &filed.item, &source.sha256).await?;
        subjects::apply_rules(
            &mut tx,
            &intake.config.genres,
            &intake.config.forms,
            filed.work,
        )
        .await?;
        filing.record(&mut tx, &proposal, filed.work).await?;
        tx.commit().await.map_err(store::Error::from)?;
        Ok::<(), IntakeError>(())
    };
    if let Err(error) = recorded.await {
        archive::remove(&target);
        return Err(error);
    }
    let replaced = match &source.replacing {
        Some(duplicate) => {
            replace(intake, root.join(&duplicate.file), target, root.join(&name)).await?;
            Some(duplicate.file.clone())
        }
        None => None,
    };
    let removed = if source.path.is_dir() {
        fs::remove_dir_all(&source.path)
    } else {
        fs::remove_file(&source.path)
    };
    let source_removed = match removed {
        Ok(()) => true,
        Err(error) => {
            tracing::warn!(path = %source.path.display(), %error, "the applied source file remains");
            false
        }
    };
    Ok(Applied {
        entry: filing.id,
        work: filed.work,
        edition: filed.edition,
        item: filed.item,
        file: Some(name),
        write_block,
        source_removed,
        replaced,
    })
}

/// Moves the replaced file `old` to the Trash, then gives the staged new file its standard name.
async fn replace(
    intake: &Intake,
    old: PathBuf,
    staged: PathBuf,
    target: PathBuf,
) -> Result<(), IntakeError> {
    let trash = Arc::clone(&intake.trash);
    tokio::task::spawn_blocking(move || {
        trash.trash(std::slice::from_ref(&old))?;
        fs::rename(&staged, &target).map_err(IntakeError::io(&target))
    })
    .await?
}

async fn apply_physical(
    intake: &Intake,
    filing: Filing,
    proposal: &Proposal,
) -> Result<Applied, IntakeError> {
    let mut tx = intake.pool.begin().await.map_err(store::Error::from)?;
    let filed = catalogue::file(&mut tx, &intake.config, &proposal.draft).await?;
    subjects::apply_rules(
        &mut tx,
        &intake.config.genres,
        &intake.config.forms,
        filed.work,
    )
    .await?;
    filing.record(&mut tx, proposal, filed.work).await?;
    tx.commit().await.map_err(store::Error::from)?;
    Ok(Applied {
        entry: filing.id,
        work: filed.work,
        edition: filed.edition,
        item: filed.item,
        file: None,
        write_block: None,
        source_removed: false,
        replaced: None,
    })
}

/// The format of the source file and the reason, if any, that its metadata is not written.
async fn inspect(
    intake: &Intake,
    source: &Path,
) -> Result<(&'static dyn Format, Option<WriteBlock>), IntakeError> {
    let formats = intake.formats.clone();
    let path = source.to_owned();
    tokio::task::spawn_blocking(move || {
        let format = formats
            .detect(&path)
            .map_err(IntakeError::format(&path))?
            .ok_or_else(|| IntakeError::Unsupported { path: path.clone() })?;
        let block = format
            .write_block(&path)
            .map_err(IntakeError::format(&path))?;
        Ok((format, block))
    })
    .await?
}
