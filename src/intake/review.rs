//! Identification of an entry into a proposal, and the edit and rejection of a proposal.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;

use super::apply::validate;
use super::capture::{Capture, CaptureDetails, photo_file};
use super::check::{self, EntryCheck};
use super::duplicate;
use super::evaluate::evaluate;
use super::identify::file_name::{self, SearchTerms};
use super::identify::isbns::isbn_candidates;
use super::identify::lookup::{self, Lookup, authorize_people};
use super::identify::score::rank;
use super::proposal::{Draft, FileFacts, ItemDraft, Proposal, RuleResults, ScoredCandidate};
use super::{Intake, IntakeError, entry};
use crate::core::isbn;
use crate::core::model::edition::{Identifier, IdentifierScheme};
use crate::core::model::intake::{IntakeId, IntakeOrigin, IntakeStatus, StoredIntakeEntry};
use crate::core::model::item::ItemKind;
use crate::core::report::report;
use crate::formats::{Creator, Format, Metadata, Registry, WriteBlock, audiobook};
use crate::store;

/// What identification reads from a file.
struct Inspected {
    format: &'static str,
    embedded: Metadata,
    isbns: Vec<String>,
    write_block: Option<WriteBlock>,
}

/// Checks the entry's files, then identifies an entry that is neither applied nor rejected and
/// stores the proposal. An inbox entry whose checks pass, that duplicates no archived item, whose
/// top candidate scores at or above `intake.apply_threshold`, and whose draft can be filed as it
/// is becomes identified; a file identical to an archived file is rejected as its duplicate; every
/// other entry goes to review, a capture always. A file in which a check finds something is not
/// read, and its entry goes to review without a proposal. A file that cannot be read leaves the
/// entry in review with the error.
///
/// # Errors
///
/// Returns [`IntakeError::NotFound`], [`IntakeError::WrongStatus`] for an applied or rejected
/// entry, [`IntakeError::Io`] when a file cannot be hashed, and [`IntakeError::Store`] when a
/// query fails.
pub async fn identify(intake: &Intake, id: IntakeId) -> Result<StoredIntakeEntry, IntakeError> {
    let stored = entry(intake, id).await?;
    ensure_open(&stored)?;
    let checks = check::run(intake, &stored, None).await?;
    let (status, proposal, error) = if check::found(&checks) {
        (IntakeStatus::Review, None, None)
    } else {
        match propose_entry(intake, &stored).await {
            Ok(proposal) => (
                status_of(intake, &proposal, &checks),
                Some(encode(id, &proposal)?),
                None,
            ),
            Err(error) => (IntakeStatus::Review, None, Some(report(&error))),
        }
    };
    store::intake::set_state(
        &intake.pool,
        id,
        status,
        proposal.as_ref(),
        error.as_deref(),
    )
    .await?;
    entry(intake, id).await
}

/// Checks and identifies a pending entry as [`identify`] does, unless it leaves the pending
/// status before the proposal is stored. A failure, or a lookup in which every source failed,
/// leaves the entry pending with the error.
///
/// # Errors
///
/// Returns [`IntakeError::NotFound`], [`IntakeError::Io`] when a file cannot be hashed, and
/// [`IntakeError::Store`] when a query fails.
pub async fn identify_pending(intake: &Intake, id: IntakeId) -> Result<(), IntakeError> {
    let stored = entry(intake, id).await?;
    if stored.entry.status != IntakeStatus::Pending {
        return Ok(());
    }
    let checks = check::run(intake, &stored, None).await?;
    let proposed = if check::found(&checks) {
        None
    } else {
        Some(propose_entry(intake, &stored).await)
    };
    let (status, proposal, error) = match proposed {
        None => (IntakeStatus::Review, None, None),
        Some(Ok(proposal))
            if proposal.candidates.is_empty()
                && !proposal.lookup_errors.is_empty()
                && proposal.duplicate.is_none() =>
        {
            let errors = proposal.lookup_errors.join("; ");
            (IntakeStatus::Pending, None, Some(errors))
        }
        Some(Ok(proposal)) => (
            status_of(intake, &proposal, &checks),
            Some(encode(id, &proposal)?),
            None,
        ),
        Some(Err(error)) => (IntakeStatus::Pending, None, Some(report(&error))),
    };
    store::intake::settle(
        &intake.pool,
        id,
        status,
        proposal.as_ref(),
        error.as_deref(),
    )
    .await?;
    Ok(())
}

/// Replaces the draft of the entry's proposal, creating the proposal of a pending entry, which
/// then goes to review, and finds the archived item that the draft duplicates. A draft without
/// a non-filing count is stored with the count of its title's leading article.
///
/// # Errors
///
/// Returns [`IntakeError::NotFound`], [`IntakeError::WrongStatus`] for an applied or rejected
/// entry, [`IntakeError::Proposal`] when the stored proposal does not decode,
/// [`IntakeError::Format`] when the inbox file's format cannot be read, and
/// [`IntakeError::Store`] when a query fails.
pub async fn edit(
    intake: &Intake,
    id: IntakeId,
    mut draft: Draft,
) -> Result<StoredIntakeEntry, IntakeError> {
    let stored = entry(intake, id).await?;
    ensure_open(&stored)?;
    draft.edition.non_filing = Some(draft.edition.non_filing_count());
    let sha256 = check::recorded_sha256(&stored).map(str::to_owned);
    let format = inbox_format(intake, &stored).await?;
    let mut proposal = match stored.entry.proposal {
        Some(value) => Proposal {
            draft,
            ..decode(id, value)?
        },
        None => Proposal {
            file: None,
            candidates: Vec::new(),
            draft,
            write_block: None,
            lookup_errors: Vec::new(),
            duplicate: None,
            copies: 0,
            missing: Vec::new(),
            rules: RuleResults::default(),
        },
    };
    duplicate::annotate(intake, &mut proposal, sha256.as_deref(), format).await?;
    evaluate(&mut proposal, &intake.config);
    let status = match stored.entry.status {
        IntakeStatus::Pending => IntakeStatus::Review,
        status => status,
    };
    store::intake::set_state(
        &intake.pool,
        id,
        status,
        Some(&encode(id, &proposal)?),
        stored.entry.error.as_deref(),
    )
    .await?;
    entry(intake, id).await
}

/// Marks an entry that is not applied as rejected, which leaves its file or photos in place.
///
/// # Errors
///
/// Returns [`IntakeError::NotFound`], [`IntakeError::WrongStatus`] for an applied entry, and
/// [`IntakeError::Store`] when a query fails.
pub async fn reject(intake: &Intake, id: IntakeId) -> Result<StoredIntakeEntry, IntakeError> {
    let stored = entry(intake, id).await?;
    if stored.entry.status == IntakeStatus::Applied {
        return Err(IntakeError::WrongStatus {
            id: id.0,
            status: stored.entry.status,
        });
    }
    store::intake::set_state(
        &intake.pool,
        id,
        IntakeStatus::Rejected,
        stored.entry.proposal.as_ref(),
        stored.entry.error.as_deref(),
    )
    .await?;
    entry(intake, id).await
}

/// Moves the files of an open entry in which a check found something to the Trash, the inbox
/// file or the capture's photos, and rejects the entry.
///
/// # Errors
///
/// Returns [`IntakeError::NotFound`], [`IntakeError::WrongStatus`] for an applied or rejected
/// entry or one in which no check found anything, [`IntakeError::Trash`] when a file is not moved, and
/// [`IntakeError::Store`] when a query fails.
pub async fn discard(intake: &Intake, id: IntakeId) -> Result<StoredIntakeEntry, IntakeError> {
    let stored = entry(intake, id).await?;
    ensure_open(&stored)?;
    let checks = check::status(intake, &stored).await?;
    if !check::found(&checks) {
        return Err(IntakeError::WrongStatus {
            id: id.0,
            status: stored.entry.status,
        });
    }
    let paths = match &stored.entry.origin {
        IntakeOrigin::Inbox { path, .. } => vec![PathBuf::from(path)],
        IntakeOrigin::Capture { .. } => store::intake::photos(&intake.pool, id)
            .await?
            .iter()
            .filter_map(|photo| photo_file(&intake.config.intake.captures, photo))
            .map(|(path, _)| path)
            .collect(),
    };
    let trash = Arc::clone(&intake.trash);
    tokio::task::spawn_blocking(move || trash.trash(&paths)).await??;
    let mut tx = intake.pool.begin().await.map_err(store::Error::from)?;
    store::intake::delete_photos(&mut *tx, id).await?;
    store::intake::set_state(
        &mut *tx,
        id,
        IntakeStatus::Rejected,
        stored.entry.proposal.as_ref(),
        stored.entry.error.as_deref(),
    )
    .await?;
    tx.commit().await.map_err(store::Error::from)?;
    entry(intake, id).await
}

/// The name of the format of the entry's inbox file, read from the file so that a draft entered
/// before identification is compared with the archived files of its format; `None` for a capture.
async fn inbox_format(
    intake: &Intake,
    stored: &StoredIntakeEntry,
) -> Result<Option<&'static str>, IntakeError> {
    let IntakeOrigin::Inbox { path, .. } = &stored.entry.origin else {
        return Ok(None);
    };
    let formats = intake.formats.clone();
    let path = PathBuf::from(path);
    tokio::task::spawn_blocking(move || {
        formats
            .detect(&path)
            .map(|format| format.map(Format::name))
            .map_err(IntakeError::format(&path))
    })
    .await?
}

/// Decodes the proposal stored on entry `id`.
pub(super) fn decode(id: IntakeId, value: Value) -> Result<Proposal, IntakeError> {
    serde_json::from_value(value).map_err(|source| IntakeError::Proposal { id: id.0, source })
}

pub(super) fn encode(id: IntakeId, proposal: &Proposal) -> Result<Value, IntakeError> {
    serde_json::to_value(proposal).map_err(|source| IntakeError::Proposal { id: id.0, source })
}

/// The status of an identified entry: rejected for an inbox file identical to an archived file;
/// identified for an inbox entry whose checks pass, that duplicates no archived item, whose top
/// candidate scores at or above `intake.apply_threshold`, whose draft lacks no value that
/// automatic intake needs, and whose draft can be filed as it is; else review.
fn status_of(intake: &Intake, proposal: &Proposal, checks: &[EntryCheck]) -> IntakeStatus {
    if proposal
        .duplicate
        .as_ref()
        .is_some_and(|duplicate| duplicate.identical)
    {
        return IntakeStatus::Rejected;
    }
    let confident = proposal.file.is_some()
        && proposal.duplicate.is_none()
        && check::blocking(checks).is_none()
        && proposal.top_score() >= intake.config.intake.apply_threshold
        && proposal.missing.is_empty()
        && validate(&proposal.draft, &intake.config).is_ok();
    if confident {
        IntakeStatus::Identified
    } else {
        IntakeStatus::Review
    }
}

/// The proposal of the entry, with what the rules decide for its draft and the values the draft
/// lacks.
async fn propose_entry(
    intake: &Intake,
    stored: &StoredIntakeEntry,
) -> Result<Proposal, IntakeError> {
    let mut proposal = match &stored.entry.origin {
        IntakeOrigin::Inbox { path, sha256 } => {
            propose_file(intake, Path::new(path), sha256).await?
        }
        IntakeOrigin::Capture { payload, .. } => {
            propose_capture(intake, stored.id, payload).await?
        }
    };
    evaluate(&mut proposal, &intake.config);
    Ok(proposal)
}

pub(super) fn ensure_open(stored: &StoredIntakeEntry) -> Result<(), IntakeError> {
    match stored.entry.status {
        IntakeStatus::Applied | IntakeStatus::Rejected => Err(IntakeError::WrongStatus {
            id: stored.id.0,
            status: stored.entry.status,
        }),
        _ => Ok(()),
    }
}

/// The proposal of an inbox file: of its embedded metadata alone when it is identical to an
/// archived file, else of the sources' candidates, with the archived item it duplicates.
async fn propose_file(intake: &Intake, path: &Path, sha256: &str) -> Result<Proposal, IntakeError> {
    let formats = intake.formats.clone();
    let owned = path.to_owned();
    let inspected = tokio::task::spawn_blocking(move || inspect(&formats, &owned)).await??;
    let audiobook = inspected.format == audiobook::NAME;
    let stem = if path.is_dir() {
        path.file_name()
    } else {
        path.file_stem()
    }
    .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned());
    let item = ItemDraft::new(ItemKind::File);
    let mut fallback = Draft::from_embedded(&inspected.embedded, &stem, item.clone());
    if audiobook {
        fallback.for_audiobook(&inspected.embedded);
    }
    let facts = FileFacts::new(
        inspected.format,
        &inspected.embedded,
        inspected.isbns.clone(),
    );
    if let Some(identical) = duplicate::identical(intake, sha256).await? {
        return Ok(Proposal {
            file: Some(facts),
            candidates: Vec::new(),
            draft: fallback,
            write_block: inspected.write_block,
            lookup_errors: Vec::new(),
            duplicate: Some(identical),
            copies: 0,
            missing: Vec::new(),
            rules: RuleResults::default(),
        });
    }
    let mut found = lookup::by_isbns(&intake.sources, &inspected.isbns).await;
    let searched_title = match &inspected.embedded.title {
        Some(title) => Some(SearchTerms {
            title: title.clone(),
            author: inspected
                .embedded
                .creators
                .first()
                .map(|creator| creator.name.clone()),
        }),
        None => file_name::search_terms(&stem),
    };
    if found.candidates.is_empty()
        && let Some(terms) = searched_title
    {
        let searched =
            lookup::by_search(&intake.sources, &terms.title, terms.author.as_deref()).await;
        found.candidates = searched.candidates;
        found.errors.extend(searched.errors);
    }
    let mut proposal = propose(
        intake,
        found,
        &inspected.embedded,
        &inspected.isbns,
        fallback,
        &item,
    )
    .await;
    if audiobook {
        proposal.draft.for_audiobook(&inspected.embedded);
        for candidate in &mut proposal.candidates {
            candidate.draft.for_audiobook(&inspected.embedded);
        }
    }
    proposal.file = Some(facts);
    proposal.write_block = inspected.write_block;
    duplicate::annotate(intake, &mut proposal, None, None).await?;
    Ok(proposal)
}

async fn propose_capture(
    intake: &Intake,
    id: IntakeId,
    payload: &Value,
) -> Result<Proposal, IntakeError> {
    let capture: Capture = serde_json::from_value(payload.clone())
        .map_err(|source| IntakeError::Payload { id: id.0, source })?;
    let isbns: Vec<String> = capture
        .isbn
        .as_deref()
        .and_then(|isbn| isbn::normalize(isbn).ok())
        .into_iter()
        .collect();
    let embedded = capture_metadata(&capture.details, &isbns);
    let item = ItemDraft {
        kind: ItemKind::Physical,
        fields: capture.fields,
        notes: capture.notes,
    };
    let found = match (&isbns[..], &embedded.title) {
        ([], Some(title)) => {
            let author = capture.details.creators.first().map(String::as_str);
            lookup::by_search(&intake.sources, title, author).await
        }
        _ => lookup::by_isbns(&intake.sources, &isbns).await,
    };
    let fallback = Draft::from_embedded(&embedded, "", item.clone());
    let mut proposal = propose(intake, found, &embedded, &isbns, fallback, &item).await;
    proposal.draft.take_details(&capture.details);
    duplicate::annotate(intake, &mut proposal, None, None).await?;
    Ok(proposal)
}

/// The metadata that a capture states: its ISBN and the values that the person kept or typed.
fn capture_metadata(details: &CaptureDetails, isbns: &[String]) -> Metadata {
    Metadata {
        title: details.title.clone(),
        subtitle: details.subtitle.clone(),
        creators: details
            .creators
            .iter()
            .map(|name| Creator {
                name: name.clone(),
                role: None,
                file_as: None,
            })
            .collect(),
        publisher: details.publisher.clone(),
        date: details.year.map(|year| year.to_string()),
        identifiers: isbns
            .iter()
            .map(|isbn| Identifier {
                scheme: IdentifierScheme::Isbn13,
                value: isbn.clone(),
            })
            .collect(),
        ..Metadata::default()
    }
}

/// Ranks the candidates, gives the people of the top one their authorized names, and drafts
/// each; the draft to apply is the top candidate's, or `fallback` without candidates.
async fn propose(
    intake: &Intake,
    found: Lookup,
    embedded: &Metadata,
    isbns: &[String],
    fallback: Draft,
    item: &ItemDraft,
) -> Proposal {
    let mut ranked = rank(found.candidates, embedded, isbns);
    let mut errors = found.errors;
    if let Some((top, _)) = ranked.first_mut() {
        errors.extend(authorize_people(&intake.sources, top).await);
    }
    let candidates: Vec<ScoredCandidate> = ranked
        .iter()
        .map(|(candidate, score)| ScoredCandidate {
            score: (*score).into(),
            draft: Draft::from_candidate(candidate, item.clone()),
            sources: candidate.sources.clone(),
        })
        .collect();
    let draft = candidates
        .first()
        .map_or(fallback, |candidate| candidate.draft.clone());
    Proposal {
        file: None,
        candidates,
        draft,
        write_block: None,
        lookup_errors: errors,
        duplicate: None,
        copies: 0,
        missing: Vec::new(),
        rules: RuleResults::default(),
    }
}

fn inspect(formats: &Registry, path: &Path) -> Result<Inspected, IntakeError> {
    let format = formats
        .detect(path)
        .map_err(IntakeError::format(path))?
        .ok_or_else(|| IntakeError::Unsupported {
            path: path.to_owned(),
        })?;
    let embedded = format.read(path).map_err(IntakeError::format(path))?;
    let isbns = isbn_candidates(format, path, &embedded).map_err(IntakeError::format(path))?;
    let write_block = format
        .write_block(path)
        .map_err(IntakeError::format(path))?;
    Ok(Inspected {
        format: format.name(),
        embedded,
        isbns,
        write_block,
    })
}
