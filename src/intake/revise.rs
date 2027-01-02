//! Revision of a filed work in the draft shape that review edits: the work, each of its editions,
//! and each of their items, read as drafts and saved from drafts through the checks and the
//! agent matching that apply uses.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use sqlx::SqliteConnection;
use utoipa::ToSchema;

use super::apply::{contributions, edition_of, validate_edition, validate_work};
use super::proposal::{ContributorDraft, EditionDraft, ItemDraft, WorkDraft};
use super::{Intake, IntakeError};
use crate::core::model::agent::{Agent, AgentId};
use crate::core::model::contribution::Contribution;
use crate::core::model::edition::{Edition, EditionId, Series};
use crate::core::model::item::{Item, ItemId, StoredItem};
use crate::core::model::subject::AssignmentSource;
use crate::core::model::work::{Form, Work, WorkId};
use crate::store::{self, agents, editions, items, subjects, works};

/// A filed work as drafts: the work with its subjects chosen by hand, and its editions with their
/// items. A saved revision may leave editions and items out, which keeps them as they are.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct WorkRevision {
    pub work: WorkDraft,
    pub editions: Vec<EditionRevision>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct EditionRevision {
    pub id: EditionId,
    /// The edition without a part; its volumes and issues are edited on their own.
    pub edition: EditionDraft,
    #[serde(default)]
    pub items: Vec<ItemRevision>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ItemRevision {
    pub id: ItemId,
    /// The item's kind, which must be its stored kind, its user fields, and its notes.
    pub item: ItemDraft,
}

/// The work as drafts.
///
/// # Errors
///
/// Returns [`IntakeError::Store`] with [`store::Error::NotFound`] when no work has the id, and
/// [`IntakeError::Store`] when a query fails.
pub async fn read(intake: &Intake, id: WorkId) -> Result<WorkRevision, IntakeError> {
    let mut conn = store::acquire(&intake.pool).await?;
    let work = stored_work(&mut conn, id).await?;
    let manual: Vec<String> = subjects::of_work(&mut *conn, id)
        .await?
        .into_iter()
        .filter(|subject| subject.source == AssignmentSource::Manual)
        .map(|subject| subject.key)
        .collect();
    let stored_editions = editions::of_work(&mut conn, id).await?;
    let ids: Vec<EditionId> = stored_editions.iter().map(|(id, _)| *id).collect();
    let stored_items = items::of_editions(&mut conn, &ids).await?;
    let named = work
        .contributions
        .iter()
        .chain(
            stored_editions
                .iter()
                .flat_map(|(_, edition)| &edition.contributions),
        )
        .copied()
        .collect::<Vec<_>>();
    let people = agents::named(&mut conn, &named).await?;
    Ok(WorkRevision {
        work: work_draft(&work, manual, &people),
        editions: stored_editions
            .iter()
            .map(|(edition_id, edition)| EditionRevision {
                id: *edition_id,
                edition: edition_draft(edition, &people),
                items: stored_items
                    .iter()
                    .filter(|stored| stored.item.edition == *edition_id)
                    .map(item_revision)
                    .collect(),
            })
            .collect(),
    })
}

/// Saves the revision in one transaction: the work's values, contributors, and subjects chosen
/// by hand; each edition's values and contributors; and each item's fields and notes. The genre
/// rules then sort the work again. A form absent from the draft is left to the genre rules.
///
/// # Errors
///
/// Returns [`IntakeError::InvalidDraft`] for a draft that apply would refuse, an edition with a
/// part, an edition or item that is not the work's, or an item of another kind; and
/// [`IntakeError::Store`] for a missing work, an invalid user field, or a failed query. Nothing
/// changes on an error.
pub async fn save(intake: &Intake, id: WorkId, revision: &WorkRevision) -> Result<(), IntakeError> {
    let config = &intake.config;
    validate_work(&revision.work, config)?;
    for edition in &revision.editions {
        validate_edition(&edition.edition)?;
        if edition.edition.part.is_some() {
            return Err(IntakeError::invalid(
                "an edition's parts are edited on their own",
            ));
        }
    }
    let mut tx = intake.pool.begin().await.map_err(store::Error::from)?;
    let work = stored_work(&mut tx, id).await?;
    let stored = stored_items(&mut tx, id, revision).await?;
    let revised = Work {
        preferred_title: revision.work.preferred_title.trim().to_owned(),
        original_title: revision
            .work
            .original_title
            .as_deref()
            .map(str::trim)
            .filter(|title| !title.is_empty())
            .map(str::to_owned),
        titles: revision.work.titles.clone(),
        original_language: revision.work.original_language.clone(),
        first_published: revision.work.first_published.clone(),
        work_type: revision.work.work_type,
        form: revised_form(revision.work.form.as_ref(), work.form),
        fields: revision.work.fields.clone(),
        contributions: contributions(&mut tx, &revision.work.contributors).await?,
        ..work
    };
    works::update(&mut tx, &config.fields, id, &revised).await?;
    subjects::replace_manual_assignments(&mut tx, id, &revision.work.subjects).await?;
    for entry in &revision.editions {
        let people = contributions(&mut tx, &entry.edition.contributors).await?;
        let original_language = revision.work.original_language.as_deref();
        let edition = edition_of(id, &entry.edition, original_language, people);
        editions::update(&mut tx, &config.fields, entry.id, &edition).await?;
        for revised in &entry.items {
            let Some(item) = stored.get(&revised.id) else {
                continue;
            };
            let item = Item {
                fields: revised.item.fields.clone(),
                notes: revised.item.notes.clone(),
                ..item.item.clone()
            };
            items::update(&mut tx, &config.fields, &revised.id, &item).await?;
        }
    }
    subjects::apply_rules(&mut tx, &config.genres, &config.forms, id).await?;
    tx.commit().await.map_err(store::Error::from)?;
    Ok(())
}

async fn stored_work(conn: &mut SqliteConnection, id: WorkId) -> Result<Work, IntakeError> {
    works::get(conn, id).await?.ok_or_else(|| {
        IntakeError::Store(store::Error::NotFound {
            entity: "work",
            id: id.0.to_string(),
        })
    })
}

/// The stored items that the revision names, each checked to be an item of the named edition,
/// which is an edition of the work, and of the stored kind.
async fn stored_items(
    conn: &mut SqliteConnection,
    work: WorkId,
    revision: &WorkRevision,
) -> Result<HashMap<ItemId, StoredItem>, IntakeError> {
    let owned: Vec<EditionId> = editions::of_work(conn, work)
        .await?
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    if let Some(stray) = revision
        .editions
        .iter()
        .find(|edition| !owned.contains(&edition.id))
    {
        return Err(IntakeError::invalid(format!(
            "the edition {} is not an edition of the work",
            stray.id.0
        )));
    }
    let stored: HashMap<ItemId, StoredItem> = items::of_editions(conn, &owned)
        .await?
        .into_iter()
        .map(|item| (item.id.clone(), item))
        .collect();
    for edition in &revision.editions {
        for revised in &edition.items {
            let matches = stored.get(&revised.id).is_some_and(|item| {
                item.item.edition == edition.id && item.item.kind == revised.item.kind
            });
            if !matches {
                return Err(IntakeError::invalid(format!(
                    "{} is not an item of that kind of the edition {}",
                    revised.id.0, edition.id.0
                )));
            }
        }
    }
    Ok(stored)
}

/// The form chosen by hand, or else the form that the genre rules chose, which they choose
/// again after the save.
fn revised_form(chosen: Option<&String>, stored: Option<Form>) -> Option<Form> {
    match chosen {
        Some(key) => Some(Form::manual(key)),
        None => stored.filter(|form| form.source == AssignmentSource::Rule),
    }
}

fn work_draft(work: &Work, subjects: Vec<String>, people: &HashMap<AgentId, Agent>) -> WorkDraft {
    WorkDraft {
        preferred_title: work.preferred_title.clone(),
        original_title: work.original_title.clone(),
        titles: work.titles.clone(),
        original_language: work.original_language.clone(),
        first_published: work.first_published.clone(),
        work_type: work.work_type,
        form: work
            .form
            .as_ref()
            .filter(|form| form.source == AssignmentSource::Manual)
            .map(|form| form.key.clone()),
        subjects,
        contributors: contributor_drafts(&work.contributions, people),
        fields: work.fields.clone(),
    }
}

fn edition_draft(edition: &Edition, people: &HashMap<AgentId, Agent>) -> EditionDraft {
    EditionDraft {
        title_proper: edition.title_proper.clone(),
        subtitle: edition.subtitle.clone(),
        non_filing: Some(edition.non_filing),
        language: edition.language.clone(),
        translated_from: edition.translated_from.clone(),
        publisher: edition.publisher.clone(),
        place: edition.place.clone(),
        year: edition.year,
        edition_statement: edition.edition_statement.clone(),
        pages: edition.pages,
        is_translation: (edition.translation_source == AssignmentSource::Manual)
            .then_some(edition.is_translation),
        series: edition.series_title.clone().map(|title| Series {
            title,
            number: edition.series_number.clone(),
        }),
        identifiers: edition.identifiers.clone(),
        classifications: edition.classifications.clone(),
        contributors: contributor_drafts(&edition.contributions, people),
        part: None,
        cover_url: edition.cover_url.clone(),
        fields: edition.fields.clone(),
    }
}

fn item_revision(stored: &StoredItem) -> ItemRevision {
    ItemRevision {
        id: stored.id.clone(),
        item: ItemDraft {
            kind: stored.item.kind,
            fields: stored.item.fields.clone(),
            notes: stored.item.notes.clone(),
        },
    }
}

/// The contributions as drafts that match their agents again on save: the display name with
/// the authorized name and the LC URI.
fn contributor_drafts(
    contributions: &[Contribution],
    people: &HashMap<AgentId, Agent>,
) -> Vec<ContributorDraft> {
    contributions
        .iter()
        .filter_map(|contribution| {
            let agent = people.get(&contribution.agent)?;
            Some(ContributorDraft {
                name: agent.display_name.clone(),
                role: Some(contribution.role),
                authorized_name: Some(agent.authorized_name.clone()),
                lc_uri: agent.lc_uri.clone(),
                wikidata_id: agent.wikidata_id.clone(),
            })
        })
        .collect()
}
