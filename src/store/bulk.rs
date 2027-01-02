//! The values that a bulk change sets on works, editions, and items, and the record of the last
//! bulk change, which stores each changed row's values before and after it.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use sqlx::types::Json;
use sqlx::{FromRow, SqliteConnection};
use time::OffsetDateTime;

use super::{Error, integer};
use crate::core::fields::FieldValues;
use crate::core::model::edition::{Classification, EditionId};
use crate::core::model::item::{ItemId, ItemKind};
use crate::core::model::location::LocationId;
use crate::core::model::subject::AssignmentSource;
use crate::core::model::work::{Form, WorkId};

/// A subject assigned to a work, by the genre rules or by hand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Assignment {
    pub key: String,
    pub source: AssignmentSource,
    /// The classification that made the rules assign the subject.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<Classification>,
}

/// The values of a work that a bulk change sets; the subjects are in order of key.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkValues {
    pub form: Option<Form>,
    pub fields: FieldValues,
    pub subjects: Vec<Assignment>,
}

/// The values of an edition that a bulk change sets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EditionValues {
    pub fields: FieldValues,
}

/// The values of an item that a bulk change sets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemValues {
    pub fields: FieldValues,
    pub location: Option<LocationId>,
}

/// A row that a bulk change sets, with its values.
#[derive(Debug, Clone, PartialEq)]
pub enum RowValues {
    Work(WorkId, WorkValues),
    Edition(EditionId, EditionValues),
    Item(ItemId, ItemValues),
}

/// A row of the last bulk change: its values before and after the change, which name the same
/// row.
#[derive(Debug, Clone, PartialEq)]
pub struct Recorded {
    pub previous: RowValues,
    pub applied: RowValues,
}

/// When the last bulk change was applied, and the count of rows it changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LastChange {
    pub applied_at: OffsetDateTime,
    pub rows: u32,
}

#[derive(FromRow)]
struct WorkRow {
    id: WorkId,
    preferred_title: String,
    form: Option<String>,
    form_source: Option<AssignmentSource>,
    form_evidence: Option<Json<Classification>>,
    fields: Json<FieldValues>,
}

#[derive(FromRow)]
struct SubjectRow {
    work_id: WorkId,
    subject_key: String,
    source: AssignmentSource,
    evidence: Option<Json<Classification>>,
}

#[derive(FromRow)]
struct EditionRow {
    id: EditionId,
    work_id: WorkId,
    fields: Json<FieldValues>,
}

#[derive(FromRow)]
struct ItemRow {
    id: ItemId,
    work_id: WorkId,
    kind: ItemKind,
    fields: Json<FieldValues>,
    location_id: Option<LocationId>,
}

#[derive(FromRow)]
struct RecordRow {
    work_id: Option<WorkId>,
    edition_id: Option<EditionId>,
    item_id: Option<ItemId>,
    previous: String,
    applied: String,
}

/// The preferred title and the values of each of the works that exist.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn works(
    conn: &mut SqliteConnection,
    ids: &[WorkId],
) -> Result<HashMap<WorkId, (String, WorkValues)>, Error> {
    let rows = sqlx::query_as::<_, WorkRow>(
        "SELECT id, preferred_title, form, form_source, form_evidence, fields FROM works \
         WHERE id IN (SELECT value FROM json_each(?))",
    )
    .bind(Json(ids))
    .fetch_all(&mut *conn)
    .await?;
    let assigned = sqlx::query_as::<_, SubjectRow>(
        "SELECT work_id, subject_key, source, evidence FROM work_subjects \
         WHERE work_id IN (SELECT value FROM json_each(?)) ORDER BY subject_key",
    )
    .bind(Json(ids))
    .fetch_all(&mut *conn)
    .await?;
    let mut subjects: HashMap<WorkId, Vec<Assignment>> = HashMap::new();
    for row in assigned {
        subjects.entry(row.work_id).or_default().push(Assignment {
            key: row.subject_key,
            source: row.source,
            evidence: row.evidence.map(|evidence| evidence.0),
        });
    }
    Ok(rows
        .into_iter()
        .map(|row| {
            let values = WorkValues {
                form: row.form.zip(row.form_source).map(|(key, source)| Form {
                    key,
                    source,
                    evidence: row.form_evidence.map(|evidence| evidence.0),
                }),
                fields: row.fields.0,
                subjects: subjects.remove(&row.id).unwrap_or_default(),
            };
            (row.id, (row.preferred_title, values))
        })
        .collect())
}

/// The editions of the works, or the editions with the ids, each with its work and values.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn editions(
    conn: &mut SqliteConnection,
    of: Selection<'_, EditionId>,
) -> Result<Vec<(WorkId, EditionId, EditionValues)>, Error> {
    let statement = match of {
        Selection::OfWorks(_) => {
            "SELECT id, work_id, fields FROM editions \
             WHERE work_id IN (SELECT value FROM json_each(?)) ORDER BY id"
        }
        Selection::Ids(_) => {
            "SELECT id, work_id, fields FROM editions \
             WHERE id IN (SELECT value FROM json_each(?)) ORDER BY id"
        }
    };
    let rows = sqlx::query_as::<_, EditionRow>(statement)
        .bind(of.ids())
        .fetch_all(&mut *conn)
        .await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let values = EditionValues {
                fields: row.fields.0,
            };
            (row.work_id, row.id, values)
        })
        .collect())
}

/// The items of the works, or the items with the ids, each with its work, kind, and values.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn items(
    conn: &mut SqliteConnection,
    of: Selection<'_, ItemId>,
) -> Result<Vec<(WorkId, ItemId, ItemKind, ItemValues)>, Error> {
    let statement = match of {
        Selection::OfWorks(_) => {
            "SELECT items.id, editions.work_id, items.kind, items.fields, \
             item_location.location_id FROM items \
             JOIN editions ON editions.id = items.edition_id \
             LEFT JOIN item_location ON item_location.item_id = items.id \
             WHERE editions.work_id IN (SELECT value FROM json_each(?)) ORDER BY items.rowid"
        }
        Selection::Ids(_) => {
            "SELECT items.id, editions.work_id, items.kind, items.fields, \
             item_location.location_id FROM items \
             JOIN editions ON editions.id = items.edition_id \
             LEFT JOIN item_location ON item_location.item_id = items.id \
             WHERE items.id IN (SELECT value FROM json_each(?)) ORDER BY items.rowid"
        }
    };
    let rows = sqlx::query_as::<_, ItemRow>(statement)
        .bind(of.ids())
        .fetch_all(&mut *conn)
        .await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let values = ItemValues {
                fields: row.fields.0,
                location: row.location_id,
            };
            (row.work_id, row.id, row.kind, values)
        })
        .collect())
}

/// The rows to read: those of some works, or those with some ids.
#[derive(Debug, Clone)]
pub enum Selection<'a, Id> {
    OfWorks(&'a [WorkId]),
    Ids(&'a [Id]),
}

impl<Id: Serialize> Selection<'_, Id> {
    /// The ids as the JSON array that `json_each` reads.
    fn ids(&self) -> Json<serde_json::Value> {
        Json(match self {
            Self::OfWorks(works) => serde_json::json!(works),
            Self::Ids(ids) => serde_json::json!(ids),
        })
    }
}

/// Writes the values of the row.
///
/// # Errors
///
/// Returns [`Error::BrokenReference`] when a subject or location does not exist, and
/// [`Error::Database`] when a query fails.
pub async fn write(conn: &mut SqliteConnection, row: &RowValues) -> Result<(), Error> {
    match row {
        RowValues::Work(id, values) => write_work(conn, *id, values).await,
        RowValues::Edition(id, values) => {
            sqlx::query("UPDATE editions SET fields = ? WHERE id = ?")
                .bind(Json(&values.fields))
                .bind(id)
                .execute(&mut *conn)
                .await?;
            Ok(())
        }
        RowValues::Item(id, values) => {
            sqlx::query("UPDATE items SET fields = ?, updated_at = ? WHERE id = ?")
                .bind(Json(&values.fields))
                .bind(OffsetDateTime::now_utc())
                .bind(id)
                .execute(&mut *conn)
                .await?;
            super::items::set_location(&mut *conn, id, values.location).await
        }
    }
}

/// Replaces the record of the last bulk change with `rows`.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn record(conn: &mut SqliteConnection, rows: &[Recorded]) -> Result<(), Error> {
    clear(conn).await?;
    let applied_at = OffsetDateTime::now_utc();
    for (position, row) in rows.iter().enumerate() {
        let (work, edition, item) = match &row.previous {
            RowValues::Work(id, _) => (Some(*id), None, None),
            RowValues::Edition(id, _) => (None, Some(*id), None),
            RowValues::Item(id, _) => (None, None, Some(id)),
        };
        sqlx::query(
            "INSERT INTO bulk_operations (position, work_id, edition_id, item_id, previous, \
             applied, applied_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(integer(position))
        .bind(work)
        .bind(edition)
        .bind(item)
        .bind(encode(&row.previous)?)
        .bind(encode(&row.applied)?)
        .bind(applied_at)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// The rows of the last bulk change in the order they were recorded.
///
/// # Errors
///
/// Returns [`Error::Invalid`] when a stored row does not decode, and [`Error::Database`] when a
/// query fails.
pub async fn recorded(conn: &mut SqliteConnection) -> Result<Vec<Recorded>, Error> {
    let rows = sqlx::query_as::<_, RecordRow>(
        "SELECT work_id, edition_id, item_id, previous, applied FROM bulk_operations \
         ORDER BY position",
    )
    .fetch_all(&mut *conn)
    .await?;
    rows.into_iter()
        .map(|row| {
            let values = |text: &str| decode(&row, text);
            Ok(Recorded {
                previous: values(&row.previous)?,
                applied: values(&row.applied)?,
            })
        })
        .collect()
}

/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn last(conn: &mut SqliteConnection) -> Result<Option<LastChange>, Error> {
    let row: Option<(OffsetDateTime, i64)> = sqlx::query_as(
        "SELECT applied_at, (SELECT count(*) FROM bulk_operations) FROM bulk_operations LIMIT 1",
    )
    .fetch_optional(&mut *conn)
    .await?;
    Ok(row.map(|(applied_at, rows)| LastChange {
        applied_at,
        rows: u32::try_from(rows).unwrap_or(u32::MAX),
    }))
}

/// Deletes the record of the last bulk change.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn clear(conn: &mut SqliteConnection) -> Result<(), Error> {
    sqlx::query("DELETE FROM bulk_operations")
        .execute(&mut *conn)
        .await?;
    Ok(())
}

async fn write_work(
    conn: &mut SqliteConnection,
    id: WorkId,
    values: &WorkValues,
) -> Result<(), Error> {
    let form = values.form.as_ref();
    sqlx::query(
        "UPDATE works SET form = ?, form_source = ?, form_evidence = ?, fields = ? WHERE id = ?",
    )
    .bind(form.map(|form| form.key.as_str()))
    .bind(form.map(|form| form.source))
    .bind(form.and_then(|form| form.evidence.as_ref()).map(Json))
    .bind(Json(&values.fields))
    .bind(id)
    .execute(&mut *conn)
    .await?;
    sqlx::query("DELETE FROM work_subjects WHERE work_id = ?")
        .bind(id)
        .execute(&mut *conn)
        .await?;
    for subject in &values.subjects {
        sqlx::query(
            "INSERT INTO work_subjects (work_id, subject_key, source, evidence) \
             VALUES (?, ?, ?, ?)",
        )
        .bind(id)
        .bind(&subject.key)
        .bind(subject.source)
        .bind(subject.evidence.as_ref().map(Json))
        .execute(&mut *conn)
        .await
        .map_err(Error::constraint("subject"))?;
    }
    Ok(())
}

fn encode(values: &RowValues) -> Result<String, Error> {
    let encoded = match values {
        RowValues::Work(_, values) => serde_json::to_string(values),
        RowValues::Edition(_, values) => serde_json::to_string(values),
        RowValues::Item(_, values) => serde_json::to_string(values),
    };
    encoded.map_err(|_| Error::Invalid {
        entity: "bulk change",
    })
}

fn decode(row: &RecordRow, text: &str) -> Result<RowValues, Error> {
    let invalid = |_| Error::Invalid {
        entity: "bulk change",
    };
    match (row.work_id, row.edition_id, &row.item_id) {
        (Some(id), _, _) => Ok(RowValues::Work(
            id,
            serde_json::from_str(text).map_err(invalid)?,
        )),
        (_, Some(id), _) => Ok(RowValues::Edition(
            id,
            serde_json::from_str(text).map_err(invalid)?,
        )),
        (_, _, Some(id)) => Ok(RowValues::Item(
            id.clone(),
            serde_json::from_str(text).map_err(invalid)?,
        )),
        (None, None, None) => Err(Error::Invalid {
            entity: "bulk change",
        }),
    }
}
