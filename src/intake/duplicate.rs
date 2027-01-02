//! The archived items that a proposal duplicates: a file identical to an archived file, and a
//! file of the same edition, part, and format as an archived file. A further physical copy is
//! never a duplicate; the proposal counts the copies of its edition instead.

use super::proposal::{Duplicate, Proposal};
use super::{Intake, IntakeError};
use crate::core::model::item::ItemKind;
use crate::store::{editions, items};

/// The archived file that is identical to the inbox file with `sha256`.
///
/// # Errors
///
/// Returns [`IntakeError::Store`] when a query fails.
pub async fn identical(intake: &Intake, sha256: &str) -> Result<Option<Duplicate>, IntakeError> {
    Ok(items::with_digest(&intake.pool, sha256)
        .await?
        .map(|(item, file)| Duplicate::of(item, file, true)))
}

/// Sets the proposal's duplicate and its count of physical copies from the catalogue as it is
/// now: an archived file identical to the inbox file with `sha256`, else a file item of the
/// edition that the draft files under, in the inbox file's format and for the draft's part. The
/// format is `format` when it is given, else the one that identification read from the file.
///
/// # Errors
///
/// Returns [`IntakeError::Store`] when a query fails.
pub async fn annotate(
    intake: &Intake,
    proposal: &mut Proposal,
    sha256: Option<&str>,
    format: Option<&str>,
) -> Result<(), IntakeError> {
    proposal.duplicate = None;
    proposal.copies = 0;
    if let Some(sha256) = sha256
        && let Some(duplicate) = identical(intake, sha256).await?
    {
        proposal.duplicate = Some(duplicate);
        return Ok(());
    }
    let edition = &proposal.draft.edition;
    let Some((stored, _)) =
        editions::find_by_identifier(&intake.pool, &edition.identifiers).await?
    else {
        return Ok(());
    };
    let format = format.or(proposal.file.as_ref().map(|facts| facts.format.as_str()));
    match (proposal.draft.item.kind, format) {
        (ItemKind::File, Some(format)) => {
            let designation = edition.part.as_ref().map(|part| part.designation.as_str());
            proposal.duplicate = items::file_of_edition(&intake.pool, stored, format, designation)
                .await?
                .map(|(item, file)| Duplicate::of(item, file, false));
        }
        (ItemKind::File, None) => {}
        (ItemKind::Physical, _) => {
            proposal.copies = items::physical_count(&intake.pool, stored).await?;
        }
    }
    Ok(())
}
