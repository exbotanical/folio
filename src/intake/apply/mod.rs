//! Apply: the draft of an entry's proposal becomes catalogue rows, and an inbox file becomes a
//! file in the archive root, in one transaction. The source file is removed only after the
//! transaction commits, so a failure at any step leaves the source and the database unchanged.

mod archive;
mod catalogue;

pub(super) use self::catalogue::{
    contributions, edition_of, validate, validate_edition, validate_work,
};

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use self::archive::Copy;
use super::proposal::Proposal;
use super::review::{decode, encode};
use super::{Intake, IntakeError, entry};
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
}

/// Applies the draft of an identified or reviewed entry. An inbox file is copied into the
/// archive root under its standard name with the catalogue's metadata written into it, unless
/// it is digitally signed; a capture becomes a physical item. The genre rules then sort the
/// work.
///
/// # Errors
///
/// Returns [`IntakeError::NotFound`], [`IntakeError::WrongStatus`] for an entry that is pending,
/// applied, or rejected, [`IntakeError::InvalidDraft`] for a draft that cannot be filed,
/// [`IntakeError::Exists`] when the standard name is taken, and the errors of reading, writing,
/// and the database.
pub async fn apply(intake: &Intake, id: IntakeId) -> Result<Applied, IntakeError> {
    apply_entry(intake, id, false).await
}

/// Applies the draft of an entry as [`apply`] does, and records that folio applied it without a
/// person's review.
///
/// # Errors
///
/// Returns the errors of [`apply`].
pub async fn apply_automatically(intake: &Intake, id: IntakeId) -> Result<Applied, IntakeError> {
    apply_entry(intake, id, true).await
}

async fn apply_entry(
    intake: &Intake,
    id: IntakeId,
    automatically: bool,
) -> Result<Applied, IntakeError> {
    let stored = entry(intake, id).await?;
    let proposal = match (stored.entry.status, stored.entry.proposal) {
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
    let filing = Filing { id, automatically };
    match source {
        Some(source) => apply_file(intake, filing, proposal, &source).await,
        None => apply_physical(intake, filing, &proposal).await,
    }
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

async fn apply_file(
    intake: &Intake,
    filing: Filing,
    mut proposal: Proposal,
    source: &Path,
) -> Result<Applied, IntakeError> {
    let (format, write_block) = inspect(intake, source).await?;
    let mut tx = intake.pool.begin().await.map_err(store::Error::from)?;
    let filed = catalogue::file(&mut tx, &intake.config, &proposal.draft).await?;
    let described = catalogue::describe(&mut tx, &filed).await?;
    let extension = format.extensions().first().copied().unwrap_or_default();
    let copy = Copy {
        source: source.to_owned(),
        root: intake.config.archive.root.clone(),
        name: described.file_name(&intake.config, &filed, extension),
        format,
        metadata: described.metadata(),
        write_block,
    };
    let target = copy.target();
    let name = copy.name.clone();
    let file = tokio::task::spawn_blocking(move || copy.run()).await??;
    proposal.write_block = write_block;
    let recorded = async {
        items::set_file(&mut *tx, &filed.item, &file).await?;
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
        let _ = fs::remove_file(&target);
        return Err(error);
    }
    let source_removed = match fs::remove_file(source) {
        Ok(()) => true,
        Err(error) => {
            tracing::warn!(path = %source.display(), %error, "the applied source file remains");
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
    })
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
