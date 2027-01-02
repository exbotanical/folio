use std::collections::HashMap;

use sqlx::types::Json;
use sqlx::{Executor, FromRow, Sqlite, SqliteConnection, SqlitePool};
use time::{Date, OffsetDateTime};

use super::search::ListFilter;
use super::{Error, Page, integer, search};
use crate::core::fields::{FieldDefinitions, FieldOwner, FieldValues};
use crate::core::model::edition::{EditionId, PartId};
use crate::core::model::item::{AudioSummary, Item, ItemFile, ItemId, ItemKind, StoredItem};
use crate::core::model::loan::{Loan, LoanId};
use crate::core::model::location::{Location, LocationId};
use crate::core::naming;

const ENTITY: &str = "item";

/// The IDs tried before a new item gives up, each of which collides with a stored ID with a
/// probability of the item count over 2^30.
const ID_ATTEMPTS: usize = 4;

#[derive(FromRow)]
struct ItemRow {
    id: ItemId,
    edition_id: EditionId,
    part_id: Option<PartId>,
    kind: ItemKind,
    fields: Json<FieldValues>,
    notes: Option<String>,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

#[derive(FromRow)]
struct FileRow {
    path: String,
    format: String,
    byte_size: u64,
    sha256: String,
    partial_md5: Option<String>,
    tracks: Option<u32>,
    duration_seconds: Option<i64>,
}

#[derive(FromRow)]
struct IdentifiedFileRow {
    item_id: ItemId,
    path: String,
    format: String,
    byte_size: u64,
    sha256: String,
    partial_md5: Option<String>,
    tracks: Option<u32>,
    duration_seconds: Option<i64>,
}

#[derive(FromRow)]
struct OwnedRow {
    edition_id: EditionId,
    title: String,
    isbns: Json<Vec<String>>,
    cursor: i64,
}

#[derive(FromRow)]
struct LocationRow {
    id: LocationId,
    parent_id: Option<LocationId>,
    name: String,
}

#[derive(FromRow)]
struct LoanRow {
    id: LoanId,
    item_id: ItemId,
    borrower: String,
    loaned_at: Date,
    due_at: Option<Date>,
    returned_at: Option<Date>,
}

impl From<LoanRow> for Loan {
    fn from(row: LoanRow) -> Self {
        Self {
            item: row.item_id,
            borrower: row.borrower,
            loaned_at: row.loaned_at,
            due_at: row.due_at,
            returned_at: row.returned_at,
        }
    }
}

/// Stores a new item under a random short ID.
///
/// # Errors
///
/// Returns [`Error::Fields`] when a user field value is invalid for the item's kind,
/// [`Error::BrokenReference`] when the edition does not exist or the part belongs to another
/// edition, [`Error::Conflict`] when every ID tried is taken, and [`Error::Database`] when a query
/// fails.
pub async fn create(
    conn: &mut SqliteConnection,
    definitions: &FieldDefinitions,
    item: &Item,
) -> Result<ItemId, Error> {
    create_with_ids(conn, definitions, item, || {
        naming::item_id(uuid::Uuid::new_v4().as_u128())
    })
    .await
}

/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn get(conn: &mut SqliteConnection, id: &ItemId) -> Result<Option<StoredItem>, Error> {
    let Some(row) = sqlx::query_as::<_, ItemRow>(
        "SELECT id, edition_id, part_id, kind, fields, notes, created_at, updated_at \
         FROM items WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?
    else {
        return Ok(None);
    };
    let file = sqlx::query_as::<_, FileRow>(
        "SELECT path, format, byte_size, sha256, partial_md5, tracks, duration_seconds \
         FROM item_files WHERE item_id = ?",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?;
    let location = sqlx::query_scalar("SELECT location_id FROM item_location WHERE item_id = ?")
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?;
    Ok(Some(StoredItem {
        id: row.id,
        item: Item {
            edition: row.edition_id,
            part: row.part_id,
            kind: row.kind,
            fields: row.fields.0,
            notes: row.notes,
        },
        file: file.map(|row| {
            let audio = audio_summary(row.tracks, row.duration_seconds);
            ItemFile {
                path: row.path,
                format: row.format,
                byte_size: row.byte_size,
                sha256: row.sha256,
                partial_md5: row.partial_md5,
                audio,
            }
        }),
        location,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }))
}

/// The items in the order they were stored, `limit` of them from `offset`. With a query, only
/// the items of the works that it matches as [`works::list`](super::works::list) does.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn list(
    pool: &SqlitePool,
    query: Option<&str>,
    offset: u32,
    limit: u32,
) -> Result<Page<StoredItem>, Error> {
    let expression = match search::filter(query) {
        ListFilter::Every => None,
        ListFilter::Matching(expression) => Some(expression),
        ListFilter::Nothing => return Ok(Page::empty()),
    };
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM items WHERE ?1 IS NULL OR edition_id IN (SELECT id FROM editions \
         WHERE work_id IN (SELECT rowid FROM work_search WHERE work_search MATCH ?1))",
    )
    .bind(&expression)
    .fetch_one(pool)
    .await?;
    let ids: Vec<ItemId> = sqlx::query_scalar(
        "SELECT id FROM items WHERE ?1 IS NULL OR edition_id IN (SELECT id FROM editions \
         WHERE work_id IN (SELECT rowid FROM work_search WHERE work_search MATCH ?1)) \
         ORDER BY rowid LIMIT ?2 OFFSET ?3",
    )
    .bind(&expression)
    .bind(integer(limit))
    .bind(integer(offset))
    .fetch_all(pool)
    .await?;
    let mut conn = pool.acquire().await?;
    let mut entries = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(item) = get(&mut conn, &id).await? {
            entries.push(item);
        }
    }
    Ok(Page {
        total: u32::try_from(total).unwrap_or(u32::MAX),
        entries,
    })
}

/// The items of the editions in the order they were stored.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn of_editions(
    conn: &mut SqliteConnection,
    editions: &[EditionId],
) -> Result<Vec<StoredItem>, Error> {
    let ids: Vec<ItemId> = sqlx::query_scalar(
        "SELECT id FROM items WHERE edition_id IN (SELECT value FROM json_each(?)) ORDER BY rowid",
    )
    .bind(Json(editions))
    .fetch_all(&mut *conn)
    .await?;
    let mut entries = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(item) = get(conn, &id).await? {
            entries.push(item);
        }
    }
    Ok(entries)
}

/// Replaces the item's values and records the time of the change.
///
/// # Errors
///
/// Returns [`Error::NotFound`] when no item has the ID, and the errors of [`create`].
pub async fn update(
    conn: &mut SqliteConnection,
    definitions: &FieldDefinitions,
    id: &ItemId,
    item: &Item,
) -> Result<(), Error> {
    definitions.validate(owner(item.kind), &item.fields)?;
    let updated = sqlx::query(
        "UPDATE items SET edition_id = ?, part_id = ?, kind = ?, fields = ?, notes = ?, \
         updated_at = ? WHERE id = ?",
    )
    .bind(item.edition)
    .bind(item.part)
    .bind(item.kind)
    .bind(Json(&item.fields))
    .bind(&item.notes)
    .bind(OffsetDateTime::now_utc())
    .bind(id)
    .execute(&mut *conn)
    .await
    .map_err(Error::constraint("edition or part"))?;
    if updated.rows_affected() == 0 {
        return Err(Error::not_found(ENTITY, &id.0));
    }
    Ok(())
}

/// Deletes the item with its file record, location, and loans, and returns the path of its file
/// relative to the archive root. The file itself is left alone.
///
/// # Errors
///
/// Returns [`Error::NotFound`] when no item has the ID, and [`Error::Database`] when a query fails.
pub async fn delete(conn: &mut SqliteConnection, id: &ItemId) -> Result<Option<String>, Error> {
    let path = sqlx::query_scalar("SELECT path FROM item_files WHERE item_id = ?")
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?;
    let deleted = sqlx::query("DELETE FROM items WHERE id = ?")
        .bind(id)
        .execute(&mut *conn)
        .await?;
    if deleted.rows_affected() == 0 {
        return Err(Error::not_found(ENTITY, &id.0));
    }
    Ok(path)
}

/// Records or replaces the file of a file item.
///
/// # Errors
///
/// Returns [`Error::Conflict`] when another item records the path, [`Error::BrokenReference`] when
/// the item does not exist, and [`Error::Database`] when a query fails.
pub async fn set_file<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    id: &ItemId,
    file: &ItemFile,
) -> Result<(), Error> {
    sqlx::query(
        "INSERT INTO item_files (item_id, path, format, byte_size, sha256, partial_md5, tracks, \
         duration_seconds) VALUES (?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT (item_id) DO UPDATE SET \
         path = excluded.path, format = excluded.format, byte_size = excluded.byte_size, \
         sha256 = excluded.sha256, partial_md5 = excluded.partial_md5, tracks = excluded.tracks, \
         duration_seconds = excluded.duration_seconds",
    )
    .bind(id)
    .bind(&file.path)
    .bind(&file.format)
    .bind(integer(file.byte_size))
    .bind(&file.sha256)
    .bind(&file.partial_md5)
    .bind(file.audio.map(|audio| audio.tracks))
    .bind(file.audio.map(|audio| integer(audio.duration_seconds)))
    .execute(db)
    .await
    .map_err(Error::constraint("file"))?;
    Ok(())
}

/// Records the SHA-256 of the inbox file that the item's archive file was made from.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn set_source_sha256<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    id: &ItemId,
    sha256: &str,
) -> Result<(), Error> {
    sqlx::query("UPDATE item_files SET source_sha256 = ? WHERE item_id = ?")
        .bind(sha256)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

/// The first file item whose archive file, or the inbox file it was made from, has the SHA-256.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn with_digest<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    sha256: &str,
) -> Result<Option<(ItemId, ItemFile)>, Error> {
    let row = sqlx::query_as::<_, IdentifiedFileRow>(
        "SELECT item_id, path, format, byte_size, sha256, partial_md5, tracks, duration_seconds \
         FROM item_files \
         WHERE sha256 = ?1 OR source_sha256 = ?1 ORDER BY rowid LIMIT 1",
    )
    .bind(sha256)
    .fetch_optional(db)
    .await?;
    Ok(row.map(identified_file))
}

/// The first file item of the edition in `format` that carries the part with `designation`, or
/// no part when `designation` is `None`.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn file_of_edition<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    edition: EditionId,
    format: &str,
    designation: Option<&str>,
) -> Result<Option<(ItemId, ItemFile)>, Error> {
    let row = sqlx::query_as::<_, IdentifiedFileRow>(
        "SELECT item_files.item_id, path, format, byte_size, sha256, partial_md5, tracks, \
         duration_seconds \
         FROM item_files JOIN items ON items.id = item_files.item_id \
         LEFT JOIN edition_parts ON edition_parts.id = items.part_id \
         WHERE items.edition_id = ?1 AND item_files.format = ?2 \
         AND edition_parts.designation IS ?3 ORDER BY items.rowid LIMIT 1",
    )
    .bind(edition)
    .bind(format)
    .bind(designation)
    .fetch_optional(db)
    .await?;
    Ok(row.map(identified_file))
}

/// The count of the edition's physical copies.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn physical_count<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    edition: EditionId,
) -> Result<u32, Error> {
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM items WHERE edition_id = ? AND kind = 'physical'")
            .bind(edition)
            .fetch_one(db)
            .await?;
    Ok(u32::try_from(count).unwrap_or(u32::MAX))
}

/// Shelves the item at `location`, or takes it off every shelf.
///
/// # Errors
///
/// Returns [`Error::BrokenReference`] when the item or the location does not exist, and
/// [`Error::Database`] when a query fails.
pub async fn set_location<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    id: &ItemId,
    location: Option<LocationId>,
) -> Result<(), Error> {
    let statement = match location {
        Some(location) => sqlx::query(
            "INSERT INTO item_location (item_id, location_id) VALUES (?, ?) \
             ON CONFLICT (item_id) DO UPDATE SET location_id = excluded.location_id",
        )
        .bind(id)
        .bind(location),
        None => sqlx::query("DELETE FROM item_location WHERE item_id = ?").bind(id),
    };
    statement
        .execute(db)
        .await
        .map_err(Error::constraint("item or location"))?;
    Ok(())
}

/// # Errors
///
/// Returns [`Error::Conflict`] when the parent has a location of that name,
/// [`Error::BrokenReference`] when the parent does not exist, and [`Error::Database`] when a query
/// fails.
pub async fn create_location(pool: &SqlitePool, location: &Location) -> Result<LocationId, Error> {
    sqlx::query_scalar("INSERT INTO locations (parent_id, name) VALUES (?, ?) RETURNING id")
        .bind(location.parent)
        .bind(&location.name)
        .fetch_one(pool)
        .await
        .map_err(Error::constraint("location"))
}

/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn location(pool: &SqlitePool, id: LocationId) -> Result<Option<Location>, Error> {
    let row =
        sqlx::query_as::<_, LocationRow>("SELECT id, parent_id, name FROM locations WHERE id = ?")
            .bind(id)
            .fetch_optional(pool)
            .await?;
    Ok(row.map(|row| Location {
        parent: row.parent_id,
        name: row.name,
    }))
}

/// Renames a location or moves it under another parent.
///
/// # Errors
///
/// Returns [`Error::NotFound`] when no location has the id, [`Error::Invalid`] when the new parent
/// is the location or one of its descendants, [`Error::Conflict`] and [`Error::BrokenReference`]
/// as [`create_location`] does, and [`Error::Database`] when a query fails.
pub async fn update_location(
    pool: &SqlitePool,
    id: LocationId,
    location: &Location,
) -> Result<(), Error> {
    let mut tx = pool.begin().await?;
    let cycle: bool = sqlx::query_scalar(
        "WITH RECURSIVE below (id) AS (SELECT ?1 UNION \
         SELECT locations.id FROM locations JOIN below ON locations.parent_id = below.id) \
         SELECT EXISTS (SELECT 1 FROM below WHERE id = ?2)",
    )
    .bind(id)
    .bind(location.parent)
    .fetch_one(&mut *tx)
    .await?;
    if cycle {
        return Err(Error::Invalid { entity: "location" });
    }
    let updated = sqlx::query("UPDATE locations SET parent_id = ?, name = ? WHERE id = ?")
        .bind(location.parent)
        .bind(&location.name)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(Error::constraint("location"))?;
    if updated.rows_affected() == 0 {
        return Err(Error::not_found("location", &id.0));
    }
    tx.commit().await?;
    Ok(())
}

/// Every location, in order of id, which puts each parent before its children.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn locations<'c>(
    db: impl Executor<'c, Database = Sqlite>,
) -> Result<Vec<(LocationId, Location)>, Error> {
    let rows =
        sqlx::query_as::<_, LocationRow>("SELECT id, parent_id, name FROM locations ORDER BY id")
            .fetch_all(db)
            .await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let location = Location {
                parent: row.parent_id,
                name: row.name,
            };
            (row.id, location)
        })
        .collect())
}

/// Deletes a location that holds no items and no other locations.
///
/// # Errors
///
/// Returns [`Error::NotFound`] when no location has the id, [`Error::BrokenReference`] when it
/// holds items or locations, and [`Error::Database`] when a query fails.
pub async fn delete_location(pool: &SqlitePool, id: LocationId) -> Result<(), Error> {
    let deleted = sqlx::query("DELETE FROM locations WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await
        .map_err(Error::constraint("location"))?;
    if deleted.rows_affected() == 0 {
        return Err(Error::not_found("location", &id.0));
    }
    Ok(())
}

/// Records a loan; an item has at most one loan without a return date.
///
/// # Errors
///
/// Returns [`Error::Conflict`] when the item has an open loan, [`Error::BrokenReference`] when the
/// item does not exist, [`Error::Invalid`] when the return date precedes the loan date, and
/// [`Error::Database`] when a query fails.
pub async fn lend(pool: &SqlitePool, loan: &Loan) -> Result<LoanId, Error> {
    sqlx::query_scalar(
        "INSERT INTO loans (item_id, borrower, loaned_at, due_at, returned_at) \
         VALUES (?, ?, ?, ?, ?) RETURNING id",
    )
    .bind(&loan.item)
    .bind(&loan.borrower)
    .bind(loan.loaned_at)
    .bind(loan.due_at)
    .bind(loan.returned_at)
    .fetch_one(pool)
    .await
    .map_err(Error::constraint("loan"))
}

/// Closes an open loan on `returned_at`.
///
/// # Errors
///
/// Returns [`Error::NotFound`] when no open loan has the id, [`Error::Invalid`] when the return
/// date precedes the loan date, and [`Error::Database`] when a query fails.
pub async fn return_loan(pool: &SqlitePool, id: LoanId, returned_at: Date) -> Result<(), Error> {
    let updated =
        sqlx::query("UPDATE loans SET returned_at = ? WHERE id = ? AND returned_at IS NULL")
            .bind(returned_at)
            .bind(id)
            .execute(pool)
            .await
            .map_err(Error::constraint("loan"))?;
    if updated.rows_affected() == 0 {
        return Err(Error::not_found("open loan", &id.0));
    }
    Ok(())
}

/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn loan(pool: &SqlitePool, id: LoanId) -> Result<Option<Loan>, Error> {
    let row = sqlx::query_as::<_, LoanRow>(
        "SELECT id, item_id, borrower, loaned_at, due_at, returned_at FROM loans WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(Loan::from))
}

/// The item's loans, oldest first.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn loans<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    item: &ItemId,
) -> Result<Vec<(LoanId, Loan)>, Error> {
    Ok(loans_of(db, std::slice::from_ref(item))
        .await?
        .remove(item)
        .unwrap_or_default())
}

/// The loans of each of the items, oldest first, under each item that has any.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn loans_of<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    items: &[ItemId],
) -> Result<HashMap<ItemId, Vec<(LoanId, Loan)>>, Error> {
    let rows = sqlx::query_as::<_, LoanRow>(
        "SELECT id, item_id, borrower, loaned_at, due_at, returned_at FROM loans \
         WHERE item_id IN (SELECT value FROM json_each(?)) ORDER BY loaned_at, id",
    )
    .bind(Json(items))
    .fetch_all(db)
    .await?;
    let mut loans: HashMap<ItemId, Vec<(LoanId, Loan)>> = HashMap::new();
    for row in rows {
        loans
            .entry(row.item_id.clone())
            .or_default()
            .push((row.id, row.into()));
    }
    Ok(loans)
}

/// Every recorded file with the ID of its item, in order of path.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn files<'c>(
    db: impl Executor<'c, Database = Sqlite>,
) -> Result<Vec<(ItemId, ItemFile)>, Error> {
    let rows = sqlx::query_as::<_, IdentifiedFileRow>(
        "SELECT item_id, path, format, byte_size, sha256, partial_md5, tracks, duration_seconds \
         FROM item_files \
         ORDER BY path",
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(identified_file).collect())
}

fn identified_file(row: IdentifiedFileRow) -> (ItemId, ItemFile) {
    let file = ItemFile {
        path: row.path,
        format: row.format,
        byte_size: row.byte_size,
        sha256: row.sha256,
        partial_md5: row.partial_md5,
        audio: audio_summary(row.tracks, row.duration_seconds),
    };
    (row.item_id, file)
}

fn audio_summary(tracks: Option<u32>, duration_seconds: Option<i64>) -> Option<AudioSummary> {
    Some(AudioSummary {
        tracks: tracks?,
        duration_seconds: u64::try_from(duration_seconds?).unwrap_or_default(),
    })
}

/// An edition that has at least one item, as the owned list of the capture app carries it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owned {
    pub edition: EditionId,
    pub title: String,
    /// The edition's ISBN-13s and ISBN-10s.
    pub isbns: Vec<String>,
    /// The position of the edition's newest item in the order items were stored.
    pub cursor: i64,
}

/// The editions whose newest item was stored after the item at `since`, in the order their
/// newest items were stored, at most `limit`.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn owned<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    since: i64,
    limit: u32,
) -> Result<Vec<Owned>, Error> {
    let rows = sqlx::query_as::<_, OwnedRow>(
        "SELECT editions.id AS edition_id, \
         concat_ws(': ', editions.title_proper, editions.subtitle) AS title, \
         (SELECT json_group_array(value) FROM edition_identifiers \
          WHERE edition_id = editions.id AND scheme IN ('isbn13', 'isbn10')) AS isbns, \
         max(items.rowid) AS cursor \
         FROM items JOIN editions ON editions.id = items.edition_id \
         GROUP BY editions.id HAVING max(items.rowid) > ? ORDER BY cursor LIMIT ?",
    )
    .bind(since)
    .bind(integer(limit))
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| Owned {
            edition: row.edition_id,
            title: row.title,
            isbns: row.isbns.0,
            cursor: row.cursor,
        })
        .collect())
}

async fn create_with_ids(
    conn: &mut SqliteConnection,
    definitions: &FieldDefinitions,
    item: &Item,
    mut next_id: impl FnMut() -> ItemId,
) -> Result<ItemId, Error> {
    definitions.validate(owner(item.kind), &item.fields)?;
    let now = OffsetDateTime::now_utc();
    for _ in 0..ID_ATTEMPTS {
        let id = next_id();
        let inserted = sqlx::query(
            "INSERT INTO items (id, edition_id, part_id, kind, fields, notes, created_at, \
             updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(item.edition)
        .bind(item.part)
        .bind(item.kind)
        .bind(Json(&item.fields))
        .bind(&item.notes)
        .bind(now)
        .bind(now)
        .execute(&mut *conn)
        .await
        .map_err(Error::constraint(ENTITY));
        match inserted {
            Ok(_) => return Ok(id),
            Err(Error::Conflict { .. }) => {}
            Err(error) => return Err(error),
        }
    }
    Err(Error::Conflict { entity: ENTITY })
}

fn owner(kind: ItemKind) -> FieldOwner {
    FieldOwner::Item {
        physical: kind == ItemKind::Physical,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::macros::date;

    use super::*;
    use crate::core::config::defaults;
    use crate::core::model::edition::{Edition, Part};
    use crate::core::model::work::{Work, WorkType};
    use crate::store::{editions, memory, works};

    fn definitions() -> FieldDefinitions {
        FieldDefinitions::from_entries(defaults::fields()).unwrap()
    }

    async fn edition(pool: &SqlitePool) -> EditionId {
        let work = works::create(
            &mut pool.acquire().await.unwrap(),
            &definitions(),
            &Work::new("Untergang des Abendlandes", WorkType::Monograph),
        )
        .await
        .unwrap();
        editions::create(
            &mut pool.acquire().await.unwrap(),
            &definitions(),
            &Edition::new(work, "The decline of the West"),
        )
        .await
        .unwrap()
    }

    fn physical(edition: EditionId) -> Item {
        Item {
            edition,
            part: None,
            kind: ItemKind::Physical,
            fields: json!({"condition": "very_good", "signed": false})
                .as_object()
                .unwrap()
                .clone(),
            notes: Some("Foxing on the endpapers".into()),
        }
    }

    fn file(path: &str) -> ItemFile {
        ItemFile {
            path: path.into(),
            format: "pdf".into(),
            byte_size: 1_048_576,
            sha256: "ab".repeat(32),
            partial_md5: Some("cd".repeat(16)),
            audio: None,
        }
    }

    #[tokio::test]
    async fn items_round_trip_with_their_file_and_location() {
        let pool = memory().await;
        let edition = edition(&pool).await;
        let part = editions::add_part(
            &pool,
            edition,
            &Part {
                designation: "v. 1".into(),
                title: None,
            },
        )
        .await
        .unwrap();
        let shelf = create_location(
            &pool,
            &Location {
                parent: None,
                name: "Study".into(),
            },
        )
        .await
        .unwrap();

        let id = create(
            &mut pool.acquire().await.unwrap(),
            &definitions(),
            &physical(edition),
        )
        .await
        .unwrap();
        set_location(&pool, &id, Some(shelf)).await.unwrap();
        let stored = get(&mut pool.acquire().await.unwrap(), &id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (
                &stored.id,
                &stored.item,
                stored.location,
                stored.file.as_ref()
            ),
            (&id, &physical(edition), Some(shelf), None)
        );
        assert_eq!(stored.created_at, stored.updated_at);

        let digital = Item {
            part: Some(part),
            kind: ItemKind::File,
            fields: FieldValues::new(),
            notes: None,
            ..physical(edition)
        };
        update(
            &mut pool.acquire().await.unwrap(),
            &definitions(),
            &id,
            &digital,
        )
        .await
        .unwrap();
        set_file(&pool, &id, &file("a.pdf")).await.unwrap();
        set_file(&pool, &id, &file("b.pdf")).await.unwrap();
        set_location(&pool, &id, None).await.unwrap();
        let stored = get(&mut pool.acquire().await.unwrap(), &id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (&stored.item, stored.location, stored.file),
            (&digital, None, Some(file("b.pdf")))
        );
        assert!(stored.updated_at >= stored.created_at);

        assert_eq!(
            delete(&mut pool.acquire().await.unwrap(), &id)
                .await
                .unwrap(),
            Some("b.pdf".to_owned())
        );
        assert_eq!(
            get(&mut pool.acquire().await.unwrap(), &id).await.unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn an_archived_file_is_found_by_its_digests_and_by_edition_format_and_part() {
        let pool = memory().await;
        let edition = edition(&pool).await;
        let volume = editions::add_part(
            &pool,
            edition,
            &Part {
                designation: "v. 1".into(),
                title: None,
            },
        )
        .await
        .unwrap();
        let mut conn = pool.acquire().await.unwrap();
        let file_item = |part| Item {
            part,
            kind: ItemKind::File,
            fields: FieldValues::new(),
            notes: None,
            ..physical(edition)
        };
        let whole = create(&mut conn, &definitions(), &file_item(None))
            .await
            .unwrap();
        let first = create(&mut conn, &definitions(), &file_item(Some(volume)))
            .await
            .unwrap();
        set_file(&mut *conn, &whole, &file("whole.pdf"))
            .await
            .unwrap();
        let other = ItemFile {
            sha256: "ef".repeat(32),
            ..file("v1.pdf")
        };
        set_file(&mut *conn, &first, &other).await.unwrap();
        set_source_sha256(&mut *conn, &first, "source")
            .await
            .unwrap();
        for _ in 0..2 {
            create(&mut conn, &definitions(), &physical(edition))
                .await
                .unwrap();
        }
        let id = |found: Option<(ItemId, ItemFile)>| found.map(|(id, _)| id);
        assert_eq!(
            (
                id(with_digest(&mut *conn, &"ab".repeat(32)).await.unwrap()),
                id(with_digest(&mut *conn, "source").await.unwrap()),
                id(with_digest(&mut *conn, "none").await.unwrap()),
            ),
            (Some(whole.clone()), Some(first.clone()), None)
        );
        assert_eq!(
            (
                id(file_of_edition(&mut *conn, edition, "pdf", None)
                    .await
                    .unwrap()),
                id(file_of_edition(&mut *conn, edition, "pdf", Some("v. 1"))
                    .await
                    .unwrap()),
                id(file_of_edition(&mut *conn, edition, "pdf", Some("v. 2"))
                    .await
                    .unwrap()),
                id(file_of_edition(&mut *conn, edition, "epub", None)
                    .await
                    .unwrap()),
                physical_count(&mut *conn, edition).await.unwrap(),
            ),
            (Some(whole), Some(first), None, None, 2)
        );
    }

    #[tokio::test]
    async fn a_colliding_id_is_replaced_by_the_next() {
        let pool = memory().await;
        let edition = edition(&pool).await;
        let fixed = || ItemId("aaaaaa".into());
        let first = create_with_ids(
            &mut pool.acquire().await.unwrap(),
            &definitions(),
            &physical(edition),
            fixed,
        )
        .await
        .unwrap();
        let mut ids = ["aaaaaa", "aaaaaa", "bbbbbb"].into_iter();
        let second = create_with_ids(
            &mut pool.acquire().await.unwrap(),
            &definitions(),
            &physical(edition),
            || ItemId(ids.next().unwrap().into()),
        )
        .await
        .unwrap();
        assert_eq!((first.0.as_str(), second.0.as_str()), ("aaaaaa", "bbbbbb"));
        assert!(matches!(
            create_with_ids(
                &mut pool.acquire().await.unwrap(),
                &definitions(),
                &physical(edition),
                fixed
            )
            .await,
            Err(Error::Conflict { .. })
        ));
    }

    #[tokio::test]
    async fn invalid_item_writes_are_errors() {
        let pool = memory().await;
        let edition = edition(&pool).await;
        let other_edition = edition_of_other_work(&pool).await;
        let foreign_part = editions::add_part(
            &pool,
            other_edition,
            &Part {
                designation: "v. 1".into(),
                title: None,
            },
        )
        .await
        .unwrap();
        let definitions = definitions();
        let file_with_copy_fields = Item {
            kind: ItemKind::File,
            ..physical(edition)
        };
        let part_of_another_edition = Item {
            part: Some(foreign_part),
            ..physical(edition)
        };
        let missing = ItemId("zzzzzz".into());
        assert!(matches!(
            create(
                &mut pool.acquire().await.unwrap(),
                &definitions,
                &file_with_copy_fields
            )
            .await,
            Err(Error::Fields(_))
        ));
        assert!(matches!(
            create(
                &mut pool.acquire().await.unwrap(),
                &definitions,
                &part_of_another_edition
            )
            .await,
            Err(Error::BrokenReference { .. })
        ));
        assert!(matches!(
            update(
                &mut pool.acquire().await.unwrap(),
                &definitions,
                &missing,
                &physical(edition)
            )
            .await,
            Err(Error::NotFound { .. })
        ));
        assert!(matches!(
            delete(&mut pool.acquire().await.unwrap(), &missing).await,
            Err(Error::NotFound { .. })
        ));
        assert!(matches!(
            set_location(&pool, &missing, Some(LocationId(9))).await,
            Err(Error::BrokenReference { .. })
        ));

        let first = create(
            &mut pool.acquire().await.unwrap(),
            &definitions,
            &physical(edition),
        )
        .await
        .unwrap();
        let second = create(
            &mut pool.acquire().await.unwrap(),
            &definitions,
            &physical(edition),
        )
        .await
        .unwrap();
        set_file(&pool, &first, &file("a.pdf")).await.unwrap();
        assert!(matches!(
            set_file(&pool, &second, &file("a.pdf")).await,
            Err(Error::Conflict { .. })
        ));
        assert!(matches!(
            editions::delete(&mut pool.acquire().await.unwrap(), edition).await,
            Err(Error::BrokenReference { .. })
        ));
        assert!(matches!(
            update(
                &mut pool.acquire().await.unwrap(),
                &definitions,
                &first,
                &file_with_copy_fields
            )
            .await,
            Err(Error::Fields(_))
        ));
    }

    async fn edition_of_other_work(pool: &SqlitePool) -> EditionId {
        let work = works::create(
            &mut pool.acquire().await.unwrap(),
            &definitions(),
            &Work::new("Iliad", WorkType::Monograph),
        )
        .await
        .unwrap();
        editions::create(
            &mut pool.acquire().await.unwrap(),
            &definitions(),
            &Edition::new(work, "The Iliad"),
        )
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn locations_nest_and_keep_their_items() {
        let pool = memory().await;
        let room = create_location(
            &pool,
            &Location {
                parent: None,
                name: "Study".into(),
            },
        )
        .await
        .unwrap();
        let shelf = Location {
            parent: Some(room),
            name: "Shelf 1".into(),
        };
        let shelf_id = create_location(&pool, &shelf).await.unwrap();
        assert_eq!(
            locations(&pool).await.unwrap(),
            [
                (
                    room,
                    Location {
                        parent: None,
                        name: "Study".into()
                    }
                ),
                (shelf_id, shelf.clone())
            ]
        );
        assert!(matches!(
            create_location(&pool, &shelf).await,
            Err(Error::Conflict { .. })
        ));
        assert!(matches!(
            delete_location(&pool, room).await,
            Err(Error::BrokenReference { .. })
        ));

        let edition = edition(&pool).await;
        let item = create(
            &mut pool.acquire().await.unwrap(),
            &definitions(),
            &physical(edition),
        )
        .await
        .unwrap();
        set_location(&pool, &item, Some(shelf_id)).await.unwrap();
        assert!(matches!(
            delete_location(&pool, shelf_id).await,
            Err(Error::BrokenReference { .. })
        ));
        set_location(&pool, &item, None).await.unwrap();
        delete_location(&pool, shelf_id).await.unwrap();
        delete_location(&pool, room).await.unwrap();
        assert!(matches!(
            delete_location(&pool, room).await,
            Err(Error::NotFound { .. })
        ));
    }

    #[tokio::test]
    async fn locations_are_renamed_and_moved_without_cycles() {
        let pool = memory().await;
        let location = |parent, name: &str| Location {
            parent,
            name: name.into(),
        };
        let room = create_location(&pool, &location(None, "Study"))
            .await
            .unwrap();
        let case = create_location(&pool, &location(Some(room), "Case"))
            .await
            .unwrap();
        let shelf = create_location(&pool, &location(Some(case), "Shelf"))
            .await
            .unwrap();
        let cases = [
            (room, location(Some(shelf), "Study")),
            (room, location(Some(room), "Study")),
            (case, location(Some(shelf), "Case")),
        ];
        for (id, moved) in cases {
            assert!(
                matches!(
                    update_location(&pool, id, &moved).await,
                    Err(Error::Invalid { .. })
                ),
                "{moved:?}"
            );
        }
        assert!(matches!(
            update_location(&pool, shelf, &location(Some(room), "Case")).await,
            Err(Error::Conflict { .. })
        ));
        assert!(matches!(
            update_location(&pool, LocationId(99), &location(None, "Attic")).await,
            Err(Error::NotFound { .. })
        ));
        update_location(&pool, shelf, &location(Some(room), "Top shelf"))
            .await
            .unwrap();
        assert_eq!(
            (
                location_of(&pool, shelf).await,
                location_of(&pool, LocationId(99)).await
            ),
            (Some(location(Some(room), "Top shelf")), None)
        );
    }

    async fn location_of(pool: &SqlitePool, id: LocationId) -> Option<Location> {
        location(pool, id).await.unwrap()
    }

    #[tokio::test]
    async fn list_pages_in_stored_order_and_filters_by_the_works_search() {
        let pool = memory().await;
        let decline = edition(&pool).await;
        let iliad = edition_of_other_work(&pool).await;
        let mut ids = Vec::new();
        for edition in [decline, iliad, decline] {
            ids.push(
                create(
                    &mut pool.acquire().await.unwrap(),
                    &definitions(),
                    &physical(edition),
                )
                .await
                .unwrap(),
            );
        }
        let listed = |page: Page<StoredItem>| {
            let ids: Vec<ItemId> = page.entries.into_iter().map(|stored| stored.id).collect();
            (page.total, ids)
        };
        let cases = [
            (None, 0, 2, (3, vec![ids[0].clone(), ids[1].clone()])),
            (None, 2, 2, (3, vec![ids[2].clone()])),
            (Some("iliad"), 0, 10, (1, vec![ids[1].clone()])),
            (Some("*"), 0, 10, (0, vec![])),
        ];
        for (query, offset, limit, expected) in cases {
            assert_eq!(
                listed(list(&pool, query, offset, limit).await.unwrap()),
                expected,
                "{query:?} {offset}"
            );
        }
    }

    async fn loan_of(pool: &SqlitePool, id: LoanId) -> Option<Loan> {
        loan(pool, id).await.unwrap()
    }

    #[tokio::test]
    async fn an_item_has_at_most_one_open_loan() {
        let pool = memory().await;
        let edition = edition(&pool).await;
        let item = create(
            &mut pool.acquire().await.unwrap(),
            &definitions(),
            &physical(edition),
        )
        .await
        .unwrap();
        let loan = |loaned_at, returned_at| Loan {
            item: item.clone(),
            borrower: "A. Reader".into(),
            loaned_at,
            due_at: Some(date!(2026 - 02 - 01)),
            returned_at,
        };
        let earlier = lend(
            &pool,
            &loan(date!(2025 - 06 - 01), Some(date!(2025 - 06 - 20))),
        )
        .await
        .unwrap();
        let open = lend(&pool, &loan(date!(2026 - 01 - 01), None))
            .await
            .unwrap();
        assert!(matches!(
            lend(&pool, &loan(date!(2026 - 01 - 02), None)).await,
            Err(Error::Conflict { .. })
        ));
        return_loan(&pool, open, date!(2026 - 01 - 15))
            .await
            .unwrap();
        assert!(matches!(
            return_loan(&pool, open, date!(2026 - 01 - 16)).await,
            Err(Error::NotFound { .. })
        ));
        assert_eq!(
            loans(&pool, &item).await.unwrap(),
            [
                (
                    earlier,
                    loan(date!(2025 - 06 - 01), Some(date!(2025 - 06 - 20)))
                ),
                (
                    open,
                    loan(date!(2026 - 01 - 01), Some(date!(2026 - 01 - 15)))
                ),
            ]
        );
        assert!(matches!(
            lend(
                &pool,
                &loan(date!(2026 - 01 - 02), Some(date!(2026 - 01 - 01)))
            )
            .await,
            Err(Error::Invalid { .. })
        ));
        assert_eq!(
            (loan_of(&pool, open).await, loan_of(&pool, LoanId(99)).await),
            (
                Some(loan(date!(2026 - 01 - 01), Some(date!(2026 - 01 - 15)))),
                None
            )
        );
    }
}
