//! The catalogue rows of an applied draft: agents, the work, the edition, the part, and the item,
//! each matched to a stored row where one exists.

use std::collections::HashMap;

use sqlx::SqliteConnection;

use crate::core::config::Config;
use crate::core::model::agent::{Agent, AgentId};
use crate::core::model::contribution::Contribution;
use crate::core::model::edition::{
    ClassificationScheme, Edition, EditionId, Identifier, Part, PartId, Series,
};
use crate::core::model::item::{Item, ItemId};
use crate::core::model::role::Role;
use crate::core::model::work::{Form, Work, WorkId};
use crate::core::naming::{self, inverted, name_forms};
use crate::formats::{Creator, Metadata};
use crate::intake::IntakeError;
use crate::intake::proposal::{ContributorDraft, Draft, EditionDraft, WorkDraft};
use crate::store::{agents, editions, items, subjects, works};

/// The rows that a draft was filed as.
pub(super) struct Filed {
    pub work: WorkId,
    pub edition: EditionId,
    pub part: Option<Part>,
    pub item: ItemId,
}

/// A filed work and edition with the agents that they name.
pub(super) struct Described {
    work: Work,
    edition: Edition,
    agents: HashMap<AgentId, Agent>,
}

/// Checks the draft: both titles are present, every contributor has a role of their level, and
/// a chosen form is in the vocabulary.
pub(in crate::intake) fn validate(draft: &Draft, config: &Config) -> Result<(), IntakeError> {
    validate_work(&draft.work, config)?;
    validate_edition(&draft.edition)
}

/// Checks the work of a draft: its title is present, every contributor has a work role, and a
/// chosen form is in the vocabulary.
pub(in crate::intake) fn validate_work(
    work: &WorkDraft,
    config: &Config,
) -> Result<(), IntakeError> {
    if work.preferred_title.trim().is_empty() {
        return Err(IntakeError::invalid("the work has no preferred title"));
    }
    check_people(&work.contributors, true)?;
    if let Some(form) = &work.form
        && !config.forms.iter().any(|rule| rule.key == *form)
    {
        return Err(IntakeError::invalid(format!(
            "{form} is not a configured form"
        )));
    }
    Ok(())
}

/// Checks the edition of a draft: its title is present and every contributor has an edition
/// role.
pub(in crate::intake) fn validate_edition(edition: &EditionDraft) -> Result<(), IntakeError> {
    if edition.title_proper.trim().is_empty() {
        return Err(IntakeError::invalid("the edition has no title"));
    }
    check_people(&edition.contributors, false)
}

fn check_people(people: &[ContributorDraft], work_level: bool) -> Result<(), IntakeError> {
    let level = if work_level { "work" } else { "edition" };
    for person in people {
        match person.role {
            None => {
                return Err(IntakeError::invalid(format!("{} has no role", person.name)));
            }
            Some(role) if role.is_work_level() != work_level => {
                return Err(IntakeError::invalid(format!(
                    "the role {} of {} does not belong to the {level}",
                    role.code(),
                    person.name
                )));
            }
            Some(_) => {}
        }
    }
    Ok(())
}

/// Files the draft: the edition that shares an identifier with it, or else a new edition of
/// the work that shares an identifier or the preferred title and first author with it, or else
/// of a new work; then the hand-chosen subjects and form, the part, and the item.
pub(super) async fn file(
    conn: &mut SqliteConnection,
    config: &Config,
    draft: &Draft,
) -> Result<Filed, IntakeError> {
    let identifiers = &draft.edition.identifiers;
    let stored = editions::find_by_identifier(&mut *conn, identifiers).await?;
    let (work, edition) = if let Some((edition, work)) = stored {
        (work, edition)
    } else {
        let work = match find_work(conn, &draft.work, identifiers).await? {
            Some(work) => work,
            None => create_work(conn, config, &draft.work).await?,
        };
        let original_language = draft.work.original_language.as_deref();
        (
            work,
            create_edition(conn, config, work, &draft.edition, original_language).await?,
        )
    };
    assign_by_hand(conn, work, &draft.work).await?;
    let part = match &draft.edition.part {
        Some(part) => Some((part_id(conn, edition, part).await?, part.clone())),
        None => None,
    };
    let item = Item {
        edition,
        part: part.as_ref().map(|(id, _)| *id),
        kind: draft.item.kind,
        fields: draft.item.fields.clone(),
        notes: draft.item.notes.clone(),
    };
    let item = items::create(&mut *conn, &config.fields, &item).await?;
    Ok(Filed {
        work,
        edition,
        part: part.map(|(_, part)| part),
        item,
    })
}

/// Files the draft onto the stored item `item` that its file replaces: the item keeps its
/// record, edition, and part, and the work gets the draft's hand-chosen subjects and form.
pub(super) async fn refile(
    conn: &mut SqliteConnection,
    draft: &Draft,
    item: &ItemId,
) -> Result<Filed, IntakeError> {
    let missing = |entity| IntakeError::Store(crate::store::Error::BrokenReference { entity });
    let stored = items::get(&mut *conn, item)
        .await?
        .ok_or_else(|| missing("item"))?;
    let edition = stored.item.edition;
    let work = editions::get(&mut *conn, edition)
        .await?
        .ok_or_else(|| missing("edition"))?
        .work;
    assign_by_hand(conn, work, &draft.work).await?;
    let part = match stored.item.part {
        Some(id) => editions::parts(&mut *conn, edition)
            .await?
            .into_iter()
            .find(|(part, _)| *part == id)
            .map(|(_, part)| part),
        None => None,
    };
    Ok(Filed {
        work,
        edition,
        part,
        item: item.clone(),
    })
}

/// Reads the filed work and edition with their agents.
pub(super) async fn describe(
    conn: &mut SqliteConnection,
    filed: &Filed,
) -> Result<Described, IntakeError> {
    let missing = |entity| IntakeError::Store(crate::store::Error::BrokenReference { entity });
    let work = works::get(&mut *conn, filed.work)
        .await?
        .ok_or_else(|| missing("work"))?;
    let edition = editions::get(&mut *conn, filed.edition)
        .await?
        .ok_or_else(|| missing("edition"))?;
    let mut agents = HashMap::new();
    for contribution in work.contributions.iter().chain(&edition.contributions) {
        if let Some(agent) = agents::get(&mut *conn, contribution.agent).await? {
            agents.insert(contribution.agent, agent);
        }
    }
    Ok(Described {
        work,
        edition,
        agents,
    })
}

impl Described {
    /// The standard filename of the item with `extension`.
    pub(super) fn file_name(&self, config: &Config, filed: &Filed, extension: &str) -> String {
        let creator = self
            .work
            .contributions
            .iter()
            .find(|contribution| contribution.role == Role::Author)
            .and_then(|contribution| self.agents.get(&contribution.agent))
            .map(|agent| agent.sort_name.as_str());
        let volume = filed
            .part
            .as_ref()
            .and_then(|part| naming::volume_number(&part.designation));
        naming::item_file_name(
            &self.work,
            &self.edition,
            creator,
            (volume, &filed.item),
            extension,
            config.naming,
        )
    }

    /// The metadata to embed in the item's file: the edition's titles and publication, every
    /// contributor with a role and a sort form, the LCSH headings as subjects, and the label of
    /// the work's form, or else of `rule_form`, as the genre.
    pub(super) fn metadata(&self, config: &Config, rule_form: Option<&Form>) -> Metadata {
        let edition = &self.edition;
        let form = self.work.form.as_ref().or(rule_form);
        let genre = form.and_then(|form| {
            config
                .forms
                .iter()
                .find(|rule| rule.key == form.key)
                .map(|rule| rule.label.clone())
        });
        Metadata {
            title: Some(edition.title_proper.clone()),
            subtitle: edition.subtitle.clone(),
            creators: self
                .work
                .contributions
                .iter()
                .chain(&edition.contributions)
                .filter_map(|contribution| {
                    let agent = self.agents.get(&contribution.agent)?;
                    Some(Creator {
                        name: agent.display_name.clone(),
                        role: Some(contribution.role),
                        file_as: Some(agent.sort_name.clone()),
                    })
                })
                .collect(),
            language: edition.language.clone(),
            publisher: edition.publisher.clone(),
            date: edition.year.map(|year| year.to_string()),
            identifiers: edition.identifiers.clone(),
            series: edition.series_title.clone().map(|title| Series {
                title,
                number: edition.series_number.clone(),
            }),
            subjects: edition
                .classifications
                .iter()
                .filter(|classification| classification.scheme == ClassificationScheme::Lcsh)
                .map(|classification| classification.value.clone())
                .collect(),
            genre,
        }
    }
}

/// The work that shares an identifier with the edition, or else the work with the preferred
/// title whose first author is the draft's first author.
async fn find_work(
    conn: &mut SqliteConnection,
    work: &WorkDraft,
    identifiers: &[Identifier],
) -> Result<Option<WorkId>, IntakeError> {
    if let Some(id) = works::find_by_identifier(&mut *conn, identifiers).await? {
        return Ok(Some(id));
    }
    let author = work
        .contributors
        .iter()
        .find(|person| person.role == Some(Role::Author));
    let creator = match author {
        Some(person) => match find_agent(conn, person).await? {
            Some(id) => Some(id),
            None => return Ok(None),
        },
        None => None,
    };
    let titles = [
        Some(work.preferred_title.as_str()),
        work.original_title.as_deref(),
    ];
    for title in titles.into_iter().flatten() {
        if let Some(id) = works::find_by_title(&mut *conn, title, creator).await? {
            return Ok(Some(id));
        }
    }
    Ok(None)
}

async fn create_work(
    conn: &mut SqliteConnection,
    config: &Config,
    draft: &WorkDraft,
) -> Result<WorkId, IntakeError> {
    let work = Work {
        original_title: draft.original_title.clone(),
        titles: draft.titles.clone(),
        original_language: draft.original_language.clone(),
        first_published: draft.first_published.clone(),
        fields: draft.fields.clone(),
        contributions: contributions(conn, &draft.contributors).await?,
        ..Work::new(&draft.preferred_title, draft.work_type)
    };
    Ok(works::create(&mut *conn, &config.fields, &work).await?)
}

async fn create_edition(
    conn: &mut SqliteConnection,
    config: &Config,
    work: WorkId,
    draft: &EditionDraft,
    original_language: Option<&str>,
) -> Result<EditionId, IntakeError> {
    let contributions = contributions(conn, &draft.contributors).await?;
    let edition = edition_of(work, draft, original_language, contributions);
    Ok(editions::create(&mut *conn, &config.fields, &edition).await?)
}

/// The edition of `work` that the draft describes, with each identifier once, and a translation
/// when the person says so or the rule finds it against the work's `original_language`.
pub(in crate::intake) fn edition_of(
    work: WorkId,
    draft: &EditionDraft,
    original_language: Option<&str>,
    contributions: Vec<Contribution>,
) -> Edition {
    let (is_translation, translation_source) = draft.translation(original_language);
    let mut identifiers = Vec::new();
    for identifier in &draft.identifiers {
        if !identifiers.contains(identifier) {
            identifiers.push(identifier.clone());
        }
    }
    Edition {
        subtitle: draft.subtitle.clone(),
        non_filing: draft.non_filing_count(),
        language: draft.language.clone(),
        translated_from: draft.translated_from.clone(),
        is_translation,
        translation_source,
        publisher: draft.publisher.clone(),
        place: draft.place.clone(),
        year: draft.year,
        edition_statement: draft.edition_statement.clone(),
        pages: draft.pages,
        series_title: draft.series.as_ref().map(|series| series.title.clone()),
        series_number: draft
            .series
            .as_ref()
            .and_then(|series| series.number.clone()),
        fields: draft.fields.clone(),
        identifiers,
        contributions,
        classifications: draft.classifications.clone(),
        cover_url: draft.cover_url.clone(),
        ..Edition::new(work, &draft.title_proper)
    }
}

/// Assigns the subjects that the draft names and sets the form it names, both as chosen by hand.
async fn assign_by_hand(
    conn: &mut SqliteConnection,
    work: WorkId,
    draft: &WorkDraft,
) -> Result<(), IntakeError> {
    for key in &draft.subjects {
        subjects::assign(&mut *conn, work, key).await?;
    }
    if let Some(key) = &draft.form {
        let form = Form::manual(key);
        works::set_form(&mut *conn, work, Some(&form)).await?;
    }
    Ok(())
}

async fn part_id(
    conn: &mut SqliteConnection,
    edition: EditionId,
    part: &Part,
) -> Result<PartId, IntakeError> {
    let stored = editions::parts(&mut *conn, edition).await?;
    if let Some((id, _)) = stored
        .iter()
        .find(|(_, stored)| stored.designation == part.designation)
    {
        return Ok(*id);
    }
    Ok(editions::add_part(&mut *conn, edition, part).await?)
}

/// The contributions of the people: each matched to a stored agent by LC URI or authorized
/// name, or stored as a new agent.
pub(in crate::intake) async fn contributions(
    conn: &mut SqliteConnection,
    people: &[ContributorDraft],
) -> Result<Vec<Contribution>, IntakeError> {
    let mut contributions = Vec::with_capacity(people.len());
    for person in people {
        let Some(role) = person.role else {
            return Err(IntakeError::invalid(format!("{} has no role", person.name)));
        };
        let agent = match find_agent(conn, person).await? {
            Some(agent) => agent,
            None => agents::create(&mut *conn, &new_agent(person)).await?,
        };
        contributions.push(Contribution { agent, role });
    }
    Ok(contributions)
}

async fn find_agent(
    conn: &mut SqliteConnection,
    person: &ContributorDraft,
) -> Result<Option<AgentId>, IntakeError> {
    Ok(agents::find(
        &mut *conn,
        person.lc_uri.as_deref(),
        &authorized_name(person),
    )
    .await?)
}

/// The authorized name of a person: the LC heading, or else the name inverted.
fn authorized_name(person: &ContributorDraft) -> String {
    person
        .authorized_name
        .clone()
        .unwrap_or_else(|| inverted(&person.name))
}

/// An agent for a person with no stored agent, whose name as given is a searchable alias when
/// it differs from the derived forms.
fn new_agent(person: &ContributorDraft) -> Agent {
    let authorized = authorized_name(person);
    let forms = name_forms(&authorized);
    let given = person.name.trim().to_owned();
    let known = [&authorized, &forms.display, &forms.sort];
    let aliases = if given.is_empty() || known.contains(&&given) {
        Vec::new()
    } else {
        vec![given]
    };
    Agent {
        display_name: forms.display,
        sort_name: forms.sort,
        lc_uri: person.lc_uri.clone(),
        wikidata_id: person.wikidata_id.clone(),
        original_script_name: None,
        notes: None,
        aliases,
        authorized_name: authorized,
    }
}
