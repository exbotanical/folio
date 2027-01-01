//! Bulk edit: one change to a selection of works, their editions, and their items, listed
//! before it is applied, recorded as it is applied, and undone once from the record.

use std::collections::{BTreeSet, HashSet};

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use sqlx::{SqliteConnection, SqlitePool};
use time::OffsetDateTime;
use utoipa::ToSchema;

use crate::core::config::Config;
use crate::core::fields::{FieldError, FieldOwner, FieldValues};
use crate::core::model::item::ItemKind;
use crate::core::model::location::LocationId;
use crate::core::model::subject::AssignmentSource;
use crate::core::model::work::{Form, WorkId};
use crate::store::bulk::{
    Assignment, EditionValues, ItemValues, Recorded, RowValues, Selection, WorkValues,
};
use crate::store::{self, items};

/// A change to a selection of works. An absent value leaves each row as it is, and `null`
/// clears it.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, ToSchema)]
pub struct BulkChange {
    /// The ids of the selected works.
    pub works: Vec<WorkId>,
    /// A form key to set as chosen by hand, or `null` to clear the form.
    #[serde(default)]
    #[schema(value_type = Option<String>)]
    pub form: Change<String>,
    /// The location to shelve the works' physical items at, or `null` to take them off every
    /// shelf.
    #[serde(default)]
    #[schema(value_type = Option<i64>)]
    pub location: Change<LocationId>,
    /// User field values by name, each set on the works, editions, or items that its field
    /// applies to; `null` removes the value.
    #[serde(default)]
    #[schema(value_type = Object)]
    pub fields: FieldValues,
    #[serde(default)]
    pub subjects: SubjectChange,
}

/// What a change does to one value: an absent key leaves it, `null` clears it, and any other
/// value sets it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Change<T> {
    #[default]
    Leave,
    Clear,
    Set(T),
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Change<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Option::<T>::deserialize(deserializer).map(|value| value.map_or(Self::Clear, Self::Set))
    }
}

/// The subjects to add to each work by hand and to remove from it; other subjects stay.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, ToSchema)]
pub struct SubjectChange {
    #[serde(default)]
    pub add: Vec<String>,
    #[serde(default)]
    pub remove: Vec<String>,
}

/// The row that a listed change sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TargetKind {
    Work,
    Edition,
    Item,
}

/// One value that a bulk change sets on one row, with the value before and after it.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct ValueChange {
    /// The work that the row belongs to.
    pub work: WorkId,
    /// The work's preferred title.
    pub title: String,
    pub target: TargetKind,
    /// The id of the work, the edition, or the item.
    pub id: String,
    /// `form`, `subjects`, `location`, or the name of a user field.
    pub field: String,
    pub before: Value,
    pub after: Value,
}

/// The last applied bulk change, which undo reverts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
pub struct LastBulkChange {
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub applied_at: OffsetDateTime,
    /// The count of works, editions, and items it changed.
    pub rows: u32,
}

/// A bulk change that cannot be listed, applied, or undone.
#[derive(Debug, thiserror::Error)]
pub enum BulkError {
    #[error("the change is not valid: {reason}")]
    Invalid { reason: String },

    #[error("the work {id} does not exist")]
    NotFound { id: i64 },

    #[error(transparent)]
    Fields(#[from] FieldError),

    #[error("no bulk change is recorded")]
    NothingToUndo,

    #[error("a row that the last bulk change set has changed since")]
    Changed,

    #[error(transparent)]
    Store(#[from] store::Error),
}

/// A row that the change sets: its work and the values before and after the change.
struct Planned {
    work: WorkId,
    title: String,
    row: Recorded,
}

/// Lists the values that the change would set, without setting them.
///
/// # Errors
///
/// Returns [`BulkError::Invalid`] for a change that names no works, an unknown form, subject,
/// location, or field, or a subject both to add and to remove; [`BulkError::NotFound`] for a
/// missing work; [`BulkError::Fields`] for a value that its field does not accept; and
/// [`BulkError::Store`] when a query fails.
pub async fn preview(
    pool: &SqlitePool,
    config: &Config,
    change: &BulkChange,
) -> Result<Vec<ValueChange>, BulkError> {
    check(pool, config, change).await?;
    let mut conn = store::acquire(pool).await?;
    let planned = plan(&mut conn, config, change).await?;
    Ok(planned.iter().flat_map(value_changes).collect())
}

/// Sets the values that [`preview`] lists and records them, with each row's previous values,
/// as the last bulk change. A change that sets nothing keeps the previous record.
///
/// # Errors
///
/// Returns the errors of [`preview`].
pub async fn apply(
    pool: &SqlitePool,
    config: &Config,
    change: &BulkChange,
) -> Result<Vec<ValueChange>, BulkError> {
    check(pool, config, change).await?;
    let mut tx = pool.begin().await.map_err(store::Error::from)?;
    let planned = plan(&mut tx, config, change).await?;
    if planned.is_empty() {
        return Ok(Vec::new());
    }
    for planned in &planned {
        store::bulk::write(&mut tx, &planned.row.applied).await?;
    }
    let rows: Vec<Recorded> = planned.iter().map(|planned| planned.row.clone()).collect();
    store::bulk::record(&mut tx, &rows).await?;
    tx.commit().await.map_err(store::Error::from)?;
    Ok(planned.iter().flat_map(value_changes).collect())
}

/// Restores the previous values of every row that the last bulk change set, and deletes its
/// record. Returns the count of rows restored.
///
/// # Errors
///
/// Returns [`BulkError::NothingToUndo`] without a record, [`BulkError::Changed`] when a row's
/// values differ from those the change set, in which case nothing changes, and
/// [`BulkError::Store`] when a query fails.
pub async fn undo(pool: &SqlitePool) -> Result<u32, BulkError> {
    let mut tx = pool.begin().await.map_err(store::Error::from)?;
    let recorded = store::bulk::recorded(&mut tx).await?;
    if recorded.is_empty() {
        return Err(BulkError::NothingToUndo);
    }
    let current = current_values(&mut tx, &recorded).await?;
    if recorded.iter().any(|row| !current.contains(&row.applied)) {
        return Err(BulkError::Changed);
    }
    for row in &recorded {
        store::bulk::write(&mut tx, &row.previous).await?;
    }
    store::bulk::clear(&mut tx).await?;
    tx.commit().await.map_err(store::Error::from)?;
    Ok(u32::try_from(recorded.len()).unwrap_or(u32::MAX))
}

/// # Errors
///
/// Returns [`BulkError::Store`] when a query fails.
pub async fn last(pool: &SqlitePool) -> Result<Option<LastBulkChange>, BulkError> {
    let mut conn = store::acquire(pool).await?;
    Ok(store::bulk::last(&mut conn)
        .await?
        .map(|last| LastBulkChange {
            applied_at: last.applied_at,
            rows: last.rows,
        }))
}

/// Checks what the change names against the configuration and the stored locations.
async fn check(pool: &SqlitePool, config: &Config, change: &BulkChange) -> Result<(), BulkError> {
    let invalid = |reason: String| Err(BulkError::Invalid { reason });
    if change.works.is_empty() {
        return invalid("the change selects no works".into());
    }
    if let Change::Set(key) = &change.form
        && !config.forms.iter().any(|rule| rule.key == *key)
    {
        return invalid(format!("{key} is not a configured form"));
    }
    let subjects = &change.subjects;
    for key in subjects.add.iter().chain(&subjects.remove) {
        if !config.genres.iter().any(|rule| rule.key == *key) {
            return invalid(format!("{key} is not a configured subject"));
        }
        if subjects.add.contains(key) && subjects.remove.contains(key) {
            return invalid(format!("{key} is both added and removed"));
        }
    }
    for name in change.fields.keys() {
        if !config
            .fields
            .iter()
            .any(|definition| definition.name == *name && definition.enabled)
        {
            return invalid(format!("no enabled field is named {name}"));
        }
    }
    if let Change::Set(location) = change.location
        && items::location(pool, location).await?.is_none()
    {
        return invalid(format!("the location {} does not exist", location.0));
    }
    Ok(())
}

/// The rows whose values the change sets, each with its values before and after.
async fn plan(
    conn: &mut SqliteConnection,
    config: &Config,
    change: &BulkChange,
) -> Result<Vec<Planned>, BulkError> {
    let works = store::bulk::works(conn, &change.works).await?;
    if let Some(missing) = change.works.iter().find(|id| !works.contains_key(id)) {
        return Err(BulkError::NotFound { id: missing.0 });
    }
    let editions = store::bulk::editions(conn, Selection::OfWorks(&change.works)).await?;
    let items = store::bulk::items(conn, Selection::OfWorks(&change.works)).await?;
    let mut planned = Vec::new();
    let mut push = |work: WorkId, previous: RowValues, applied: RowValues| {
        if previous != applied {
            let title = works.get(&work).map(|(title, _)| title.clone());
            planned.push(Planned {
                work,
                title: title.unwrap_or_default(),
                row: Recorded { previous, applied },
            });
        }
    };
    for id in unique(&change.works) {
        let Some((_, values)) = works.get(&id) else {
            continue;
        };
        let applied = changed_work(config, change, values)?;
        push(
            id,
            RowValues::Work(id, values.clone()),
            RowValues::Work(id, applied),
        );
    }
    for (work, id, values) in editions {
        let fields = changed_fields(config, change, FieldOwner::Edition, &values.fields)?;
        push(
            work,
            RowValues::Edition(id, values),
            RowValues::Edition(id, EditionValues { fields }),
        );
    }
    for (work, id, kind, values) in items {
        let applied = changed_item(config, change, kind, &values)?;
        push(
            work,
            RowValues::Item(id.clone(), values),
            RowValues::Item(id, applied),
        );
    }
    Ok(planned)
}

fn changed_work(
    config: &Config,
    change: &BulkChange,
    values: &WorkValues,
) -> Result<WorkValues, BulkError> {
    let form = match &change.form {
        Change::Leave => values.form.clone(),
        Change::Clear => None,
        Change::Set(key) => Some(Form {
            key: key.clone(),
            source: AssignmentSource::Manual,
        }),
    };
    let mut subjects: Vec<Assignment> = values
        .subjects
        .iter()
        .filter(|subject| !change.subjects.remove.contains(&subject.key))
        .cloned()
        .collect();
    for key in unique(&change.subjects.add) {
        if !subjects.iter().any(|subject| subject.key == key) {
            subjects.push(Assignment {
                key,
                source: AssignmentSource::Manual,
            });
        }
    }
    subjects.sort_by(|first, second| first.key.cmp(&second.key));
    Ok(WorkValues {
        form,
        fields: changed_fields(config, change, FieldOwner::Work, &values.fields)?,
        subjects,
    })
}

fn changed_item(
    config: &Config,
    change: &BulkChange,
    kind: ItemKind,
    values: &ItemValues,
) -> Result<ItemValues, BulkError> {
    let physical = kind == ItemKind::Physical;
    let owner = FieldOwner::Item { physical };
    let location = match change.location {
        Change::Set(location) if physical => Some(location),
        Change::Clear if physical => None,
        _ => values.location,
    };
    Ok(ItemValues {
        fields: changed_fields(config, change, owner, &values.fields)?,
        location,
    })
}

/// The values with the change's fields that belong to `owner` set or removed, validated as a
/// single edit validates them.
fn changed_fields(
    config: &Config,
    change: &BulkChange,
    owner: FieldOwner,
    values: &FieldValues,
) -> Result<FieldValues, BulkError> {
    let mut changed = values.clone();
    for (name, value) in &change.fields {
        let belongs = config
            .fields
            .iter()
            .any(|definition| definition.name == *name && owner.accepts(definition.applies_to));
        match value {
            _ if !belongs => {}
            Value::Null => {
                changed.remove(name);
            }
            value => {
                changed.insert(name.clone(), value.clone());
            }
        }
    }
    if changed != *values {
        config.fields.validate(owner, &changed)?;
    }
    Ok(changed)
}

/// The current values of the rows that the record names.
async fn current_values(
    conn: &mut SqliteConnection,
    recorded: &[Recorded],
) -> Result<Vec<RowValues>, BulkError> {
    let mut works = Vec::new();
    let mut editions = Vec::new();
    let mut items = Vec::new();
    for row in recorded {
        match &row.applied {
            RowValues::Work(id, _) => works.push(*id),
            RowValues::Edition(id, _) => editions.push(*id),
            RowValues::Item(id, _) => items.push(id.clone()),
        }
    }
    let mut current: Vec<RowValues> = store::bulk::works(conn, &works)
        .await?
        .into_iter()
        .map(|(id, (_, values))| RowValues::Work(id, values))
        .collect();
    current.extend(
        store::bulk::editions(conn, Selection::Ids(&editions))
            .await?
            .into_iter()
            .map(|(_, id, values)| RowValues::Edition(id, values)),
    );
    current.extend(
        store::bulk::items(conn, Selection::Ids(&items))
            .await?
            .into_iter()
            .map(|(_, id, _, values)| RowValues::Item(id, values)),
    );
    Ok(current)
}

/// The listed changes of one row: one per value that differs.
fn value_changes(planned: &Planned) -> Vec<ValueChange> {
    let line = |target, id: String, field: &str, before: Value, after: Value| ValueChange {
        work: planned.work,
        title: planned.title.clone(),
        target,
        id,
        field: field.to_owned(),
        before,
        after,
    };
    let mut lines = Vec::new();
    match (&planned.row.previous, &planned.row.applied) {
        (RowValues::Work(id, before), RowValues::Work(_, after)) => {
            let id = id.0.to_string();
            let form = |values: &WorkValues| {
                values
                    .form
                    .as_ref()
                    .map_or(Value::Null, |form| Value::from(form.key.clone()))
            };
            let subjects = |values: &WorkValues| {
                Value::from(
                    values
                        .subjects
                        .iter()
                        .map(|subject| subject.key.clone())
                        .collect::<Vec<_>>(),
                )
            };
            for (field, before, after) in [
                ("form", form(before), form(after)),
                ("subjects", subjects(before), subjects(after)),
            ] {
                if before != after {
                    lines.push(line(TargetKind::Work, id.clone(), field, before, after));
                }
            }
            lines.extend(field_lines(
                &before.fields,
                &after.fields,
                |field, old, new| line(TargetKind::Work, id.clone(), field, old, new),
            ));
        }
        (RowValues::Edition(id, before), RowValues::Edition(_, after)) => {
            let id = id.0.to_string();
            lines.extend(field_lines(
                &before.fields,
                &after.fields,
                |field, old, new| line(TargetKind::Edition, id.clone(), field, old, new),
            ));
        }
        (RowValues::Item(id, before), RowValues::Item(_, after)) => {
            let location = |values: &ItemValues| {
                values
                    .location
                    .map_or(Value::Null, |location| Value::from(location.0))
            };
            if before.location != after.location {
                lines.push(line(
                    TargetKind::Item,
                    id.0.clone(),
                    "location",
                    location(before),
                    location(after),
                ));
            }
            lines.extend(field_lines(
                &before.fields,
                &after.fields,
                |field, old, new| line(TargetKind::Item, id.0.clone(), field, old, new),
            ));
        }
        _ => {}
    }
    lines
}

/// One line per field whose value differs, in order of name.
fn field_lines(
    before: &FieldValues,
    after: &FieldValues,
    line: impl Fn(&str, Value, Value) -> ValueChange,
) -> Vec<ValueChange> {
    let names: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    names
        .into_iter()
        .filter_map(|name| {
            let old = before.get(name).cloned().unwrap_or(Value::Null);
            let new = after.get(name).cloned().unwrap_or(Value::Null);
            (old != new).then(|| line(name, old, new))
        })
        .collect()
}

/// The values in their first order, each once.
fn unique<T: Clone + Eq + std::hash::Hash>(values: &[T]) -> Vec<T> {
    let mut seen = HashSet::new();
    values
        .iter()
        .filter(|value| seen.insert((*value).clone()))
        .cloned()
        .collect()
}
