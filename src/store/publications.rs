//! The publications that the OPDS catalogue lists: each volume of an edition that has files, or
//! the edition itself when its files carry no volume, with the files and the contributors. An
//! audiobook is not a file of a publication.

use sqlx::{FromRow, SqliteConnection, SqlitePool};
use time::OffsetDateTime;

use super::{Error, Page, agents, editions, integer, search, works};
use crate::core::model::agent::{Agent, AgentId};
use crate::core::model::edition::{Edition, EditionId, Part, PartId};
use crate::core::model::item::ItemId;
use crate::core::model::role::Role;
use crate::core::model::work::{Work, WorkId};

/// The publications that a feed lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter<'a> {
    /// Every publication, the most recently changed first.
    Recent,
    /// The works assigned a subject or one of its descendants.
    Subject(&'a str),
    /// The works and editions that an agent contributed to.
    Agent(AgentId),
    /// The works of a form.
    Form(&'a str),
    /// The works that a search query matches.
    Search(&'a str),
}

/// A volume or an edition with files.
#[derive(Debug, Clone, PartialEq)]
pub struct Publication {
    pub work_id: WorkId,
    pub work: Work,
    pub edition_id: EditionId,
    pub edition: Edition,
    pub part: Option<Part>,
    /// The items with their format names, in order of format.
    pub files: Vec<(ItemId, String)>,
    /// The contributors of the work and then of the edition, with their roles.
    pub contributors: Vec<(Role, Agent)>,
    /// The time the newest of its items last changed.
    pub modified: OffsetDateTime,
}

#[derive(FromRow)]
struct GroupRow {
    edition_id: EditionId,
    part_id: Option<PartId>,
    modified: OffsetDateTime,
}

#[derive(FromRow)]
struct AgentRow {
    id: AgentId,
    display_name: String,
    sort_name: String,
}

/// The publications that `filter` selects, `limit` of them from `offset`.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn page(
    pool: &SqlitePool,
    filter: Filter<'_>,
    offset: u32,
    limit: u32,
) -> Result<Page<Publication>, Error> {
    let (subject, agent, form, query) = match filter {
        Filter::Recent => (None, None, None, None),
        Filter::Subject(key) => (Some(key), None, None, None),
        Filter::Agent(id) => (None, Some(id), None, None),
        Filter::Form(key) => (None, None, Some(key), None),
        Filter::Search(text) => {
            let Some(expression) = search::match_expression(text) else {
                return Ok(Page::empty());
            };
            (None, None, None, Some(expression))
        }
    };
    let recent = filter == Filter::Recent;
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM (SELECT 1 FROM items \
         JOIN item_files ON item_files.item_id = items.id AND item_files.format <> 'audiobook' \
         JOIN editions ON editions.id = items.edition_id \
         WHERE (?1 IS NULL OR editions.work_id IN (SELECT work_id FROM work_subjects \
                WHERE subject_key = ?1 OR substr(subject_key, 1, length(?1) + 1) = ?1 || '/')) \
           AND (?2 IS NULL OR editions.work_id IN \
                (SELECT work_id FROM work_agents WHERE agent_id = ?2)) \
           AND (?3 IS NULL OR editions.work_id IN (SELECT id FROM works WHERE form = ?3)) \
           AND (?4 IS NULL OR editions.work_id IN \
                (SELECT rowid FROM work_search WHERE work_search MATCH ?4)) \
         GROUP BY items.edition_id, items.part_id)",
    )
    .bind(subject)
    .bind(agent)
    .bind(form)
    .bind(&query)
    .fetch_one(pool)
    .await?;
    let groups = sqlx::query_as::<_, GroupRow>(
        "SELECT items.edition_id, items.part_id, max(items.updated_at) AS modified FROM items \
         JOIN item_files ON item_files.item_id = items.id AND item_files.format <> 'audiobook' \
         JOIN editions ON editions.id = items.edition_id \
         LEFT JOIN edition_parts ON edition_parts.id = items.part_id \
         WHERE (?1 IS NULL OR editions.work_id IN (SELECT work_id FROM work_subjects \
                WHERE subject_key = ?1 OR substr(subject_key, 1, length(?1) + 1) = ?1 || '/')) \
           AND (?2 IS NULL OR editions.work_id IN \
                (SELECT work_id FROM work_agents WHERE agent_id = ?2)) \
           AND (?3 IS NULL OR editions.work_id IN (SELECT id FROM works WHERE form = ?3)) \
           AND (?4 IS NULL OR editions.work_id IN \
                (SELECT rowid FROM work_search WHERE work_search MATCH ?4)) \
         GROUP BY items.edition_id, items.part_id \
         ORDER BY CASE WHEN ?5 THEN max(items.updated_at) END DESC, \
                  (SELECT preferred_title FROM works WHERE works.id = editions.work_id) \
                  COLLATE NOCASE, \
                  editions.id, edition_parts.position \
         LIMIT ?6 OFFSET ?7",
    )
    .bind(subject)
    .bind(agent)
    .bind(form)
    .bind(&query)
    .bind(recent)
    .bind(integer(limit))
    .bind(integer(offset))
    .fetch_all(pool)
    .await?;
    let mut conn = super::acquire(pool).await?;
    let mut entries = Vec::with_capacity(groups.len());
    for group in groups {
        entries.extend(publication(&mut conn, group).await?);
    }
    Ok(Page {
        total: u32::try_from(total).unwrap_or(u32::MAX),
        entries,
    })
}

/// The agents who contributed to a work with files or to one of its editions, in order of sort
/// name, `limit` of them from `offset`.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn agents(
    pool: &SqlitePool,
    offset: u32,
    limit: u32,
) -> Result<Page<(AgentId, String, String)>, Error> {
    let total: i64 = sqlx::query_scalar(
        "SELECT count(DISTINCT agent_id) FROM work_agents WHERE work_id IN (\
         SELECT editions.work_id FROM editions \
         JOIN items ON items.edition_id = editions.id \
         JOIN item_files ON item_files.item_id = items.id AND item_files.format <> 'audiobook')",
    )
    .fetch_one(pool)
    .await?;
    let rows = sqlx::query_as::<_, AgentRow>(
        "SELECT id, display_name, sort_name FROM agents WHERE id IN (\
         SELECT agent_id FROM work_agents WHERE work_id IN (\
         SELECT editions.work_id FROM editions \
         JOIN items ON items.edition_id = editions.id \
         JOIN item_files ON item_files.item_id = items.id AND item_files.format <> 'audiobook')) \
         ORDER BY sort_name COLLATE NOCASE, id LIMIT ? OFFSET ?",
    )
    .bind(integer(limit))
    .bind(integer(offset))
    .fetch_all(pool)
    .await?;
    Ok(Page {
        total: u32::try_from(total).unwrap_or(u32::MAX),
        entries: rows
            .into_iter()
            .map(|row| (row.id, row.display_name, row.sort_name))
            .collect(),
    })
}

/// The form keys of the works with files.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn forms(pool: &SqlitePool) -> Result<Vec<String>, Error> {
    Ok(sqlx::query_scalar(
        "SELECT DISTINCT form FROM works WHERE form IS NOT NULL AND id IN (\
         SELECT editions.work_id FROM editions \
         JOIN items ON items.edition_id = editions.id \
         JOIN item_files ON item_files.item_id = items.id AND item_files.format <> 'audiobook') \
         ORDER BY form",
    )
    .fetch_all(pool)
    .await?)
}

async fn publication(
    conn: &mut SqliteConnection,
    group: GroupRow,
) -> Result<Option<Publication>, Error> {
    let Some(edition) = editions::get(&mut *conn, group.edition_id).await? else {
        return Ok(None);
    };
    let Some(work) = works::get(&mut *conn, edition.work).await? else {
        return Ok(None);
    };
    let part = match group.part_id {
        Some(id) => editions::parts(&mut *conn, group.edition_id)
            .await?
            .into_iter()
            .find(|(part_id, _)| *part_id == id)
            .map(|(_, part)| part),
        None => None,
    };
    let files: Vec<(ItemId, String)> = sqlx::query_as(
        "SELECT items.id, item_files.format FROM items \
         JOIN item_files ON item_files.item_id = items.id AND item_files.format <> 'audiobook' \
         WHERE items.edition_id = ? AND items.part_id IS ? ORDER BY item_files.format, items.id",
    )
    .bind(group.edition_id)
    .bind(group.part_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut contributors = Vec::new();
    for contribution in work.contributions.iter().chain(&edition.contributions) {
        if let Some(agent) = agents::get(&mut *conn, contribution.agent).await? {
            contributors.push((contribution.role, agent));
        }
    }
    Ok(Some(Publication {
        work_id: edition.work,
        work,
        edition_id: group.edition_id,
        edition,
        part,
        files,
        contributors,
        modified: group.modified,
    }))
}
