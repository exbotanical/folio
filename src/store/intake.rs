use serde_json::Value;
use sqlx::sqlite::SqliteRow;
use sqlx::types::Json;
use sqlx::{Connection, Executor, FromRow, Row, Sqlite, SqliteConnection};
use time::OffsetDateTime;
use uuid::Uuid;

use super::Error;
use crate::core::model::intake::{
    IntakeEntry, IntakeId, IntakeOrigin, IntakeStatus, StoredIntakeEntry,
};
use crate::core::model::work::WorkId;

const ENTITY: &str = "intake entry";

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(rename_all = "snake_case")]
enum IntakeSource {
    Inbox,
    Capture,
}

struct EntryRow(StoredIntakeEntry);

impl FromRow<'_, SqliteRow> for EntryRow {
    fn from_row(row: &SqliteRow) -> Result<Self, sqlx::Error> {
        let origin = match row.try_get("source")? {
            IntakeSource::Inbox => IntakeOrigin::Inbox {
                path: row.try_get("path")?,
                sha256: row.try_get("sha256")?,
            },
            IntakeSource::Capture => IntakeOrigin::Capture {
                uuid: Uuid::parse_str(row.try_get("capture_uuid")?).map_err(|error| {
                    sqlx::Error::ColumnDecode {
                        index: "capture_uuid".to_owned(),
                        source: Box::new(error),
                    }
                })?,
                payload: row.try_get::<Json<Value>, _>("payload")?.0,
            },
        };
        let proposal: Option<Json<Value>> = row.try_get("proposal")?;
        Ok(Self(StoredIntakeEntry {
            id: row.try_get("id")?,
            entry: IntakeEntry {
                origin,
                status: row.try_get("status")?,
                proposal: proposal.map(|proposal| proposal.0),
                error: row.try_get("error")?,
            },
            applied_work: row.try_get("applied_work")?,
            applied_automatically: row.try_get("applied_automatically")?,
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
        }))
    }
}

/// # Errors
///
/// Returns [`Error::Conflict`] when another capture has the UUID, and [`Error::Database`] when a
/// query fails.
pub async fn create<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    entry: &IntakeEntry,
) -> Result<IntakeId, Error> {
    let (source, path, sha256, uuid, payload) = match &entry.origin {
        IntakeOrigin::Inbox { path, sha256 } => (
            IntakeSource::Inbox,
            Some(path.as_str()),
            Some(sha256.as_str()),
            None,
            None,
        ),
        IntakeOrigin::Capture { uuid, payload } => (
            IntakeSource::Capture,
            None,
            None,
            Some(uuid.hyphenated().to_string()),
            Some(Json(payload)),
        ),
    };
    let now = OffsetDateTime::now_utc();
    sqlx::query_scalar(
        "INSERT INTO intake_entries (source, path, sha256, capture_uuid, payload, status, \
         proposal, error, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
         RETURNING id",
    )
    .bind(source)
    .bind(path)
    .bind(sha256)
    .bind(uuid)
    .bind(payload)
    .bind(entry.status)
    .bind(entry.proposal.as_ref().map(Json))
    .bind(&entry.error)
    .bind(now)
    .bind(now)
    .fetch_one(db)
    .await
    .map_err(Error::constraint(ENTITY))
}

/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn get<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    id: IntakeId,
) -> Result<Option<StoredIntakeEntry>, Error> {
    let row = sqlx::query_as::<_, EntryRow>(
        "SELECT id, source, path, sha256, capture_uuid, payload, status, proposal, error, \
         applied_work, applied_automatically, created_at, updated_at FROM intake_entries \
         WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(db)
    .await?;
    Ok(row.map(|row| row.0))
}

/// The id of the capture with this UUID.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn capture_id<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    uuid: Uuid,
) -> Result<Option<IntakeId>, Error> {
    Ok(
        sqlx::query_scalar("SELECT id FROM intake_entries WHERE capture_uuid = ?")
            .bind(uuid.hyphenated().to_string())
            .fetch_optional(db)
            .await?,
    )
}

/// Whether an entry that is not applied has the path, which makes the file recorded without its
/// SHA-256.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn has_open_path<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    path: &str,
) -> Result<bool, Error> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM intake_entries WHERE path = ? AND status <> 'applied')",
    )
    .bind(path)
    .fetch_one(db)
    .await?)
}

/// Whether an inbox file is already recorded: an entry that is not applied has its path or its
/// SHA-256. A file identical to an archived one is not recorded by this, so that identification
/// marks it a duplicate.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn is_recorded<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    path: &str,
    sha256: &str,
) -> Result<bool, Error> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM intake_entries \
         WHERE (path = ?1 OR sha256 = ?2) AND status <> 'applied')",
    )
    .bind(path)
    .bind(sha256)
    .fetch_one(db)
    .await?)
}

/// The entries with `status`, or every entry, oldest first.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn list<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    status: Option<IntakeStatus>,
) -> Result<Vec<StoredIntakeEntry>, Error> {
    let rows = sqlx::query_as::<_, EntryRow>(
        "SELECT id, source, path, sha256, capture_uuid, payload, status, proposal, error, \
         applied_work, applied_automatically, created_at, updated_at FROM intake_entries \
         WHERE ?1 IS NULL OR status = ?1 ORDER BY id",
    )
    .bind(status)
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|row| row.0).collect())
}

/// Sets the entry's status, proposal, and error, and records the time of the change.
///
/// # Errors
///
/// Returns [`Error::NotFound`] when no entry has the id, and [`Error::Database`] when a query
/// fails.
pub async fn set_state<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    id: IntakeId,
    status: IntakeStatus,
    proposal: Option<&Value>,
    error: Option<&str>,
) -> Result<(), Error> {
    let updated = sqlx::query(
        "UPDATE intake_entries SET status = ?, proposal = ?, error = ?, updated_at = ? \
         WHERE id = ?",
    )
    .bind(status)
    .bind(proposal.map(Json))
    .bind(error)
    .bind(OffsetDateTime::now_utc())
    .bind(id)
    .execute(db)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(Error::not_found(ENTITY, &id.0));
    }
    Ok(())
}

/// Sets the state of an entry that is still pending, as [`set_state`] does, and returns whether
/// it was pending.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn settle<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    id: IntakeId,
    status: IntakeStatus,
    proposal: Option<&Value>,
    error: Option<&str>,
) -> Result<bool, Error> {
    let updated = sqlx::query(
        "UPDATE intake_entries SET status = ?, proposal = ?, error = ?, updated_at = ? \
         WHERE id = ? AND status = 'pending'",
    )
    .bind(status)
    .bind(proposal.map(Json))
    .bind(error)
    .bind(OffsetDateTime::now_utc())
    .bind(id)
    .execute(db)
    .await?;
    Ok(updated.rows_affected() > 0)
}

/// Records the work that applying the entry filed it under, and whether folio applied it
/// without a person's review.
///
/// # Errors
///
/// Returns [`Error::NotFound`] when no entry has the id, and [`Error::Database`] when a query
/// fails.
pub async fn set_applied<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    id: IntakeId,
    work: WorkId,
    automatically: bool,
) -> Result<(), Error> {
    let updated = sqlx::query(
        "UPDATE intake_entries SET applied_work = ?, applied_automatically = ? WHERE id = ?",
    )
    .bind(work)
    .bind(automatically)
    .bind(id)
    .execute(db)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(Error::not_found(ENTITY, &id.0));
    }
    Ok(())
}

/// Deletes the entry with its photo records.
///
/// # Errors
///
/// Returns [`Error::NotFound`] when no entry has the id, and [`Error::Database`] when a query
/// fails.
pub async fn delete<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    id: IntakeId,
) -> Result<(), Error> {
    let deleted = sqlx::query("DELETE FROM intake_entries WHERE id = ?")
        .bind(id)
        .execute(db)
        .await?;
    if deleted.rows_affected() == 0 {
        return Err(Error::not_found(ENTITY, &id.0));
    }
    Ok(())
}

/// A stored photo of a capture: its path relative to the capture folder, and the SHA-256 of
/// its content, which its check results are kept under.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct StoredPhoto {
    pub path: String,
    pub sha256: Option<String>,
}

/// Records a capture with its stored photos in order.
///
/// # Errors
///
/// Returns [`Error::Conflict`] when another capture has the UUID, and [`Error::Database`] when a
/// query fails.
pub async fn create_capture(
    conn: &mut SqliteConnection,
    entry: &IntakeEntry,
    photos: &[StoredPhoto],
) -> Result<IntakeId, Error> {
    let mut tx = conn.begin().await?;
    let id = create(&mut *tx, entry).await?;
    for photo in photos {
        add_photo(&mut *tx, id, photo).await?;
    }
    tx.commit().await?;
    Ok(id)
}

/// Appends a stored photo to a capture entry.
///
/// # Errors
///
/// Returns [`Error::BrokenReference`] when the entry does not exist, and [`Error::Database`] when a
/// query fails.
pub async fn add_photo<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    entry: IntakeId,
    photo: &StoredPhoto,
) -> Result<(), Error> {
    sqlx::query(
        "INSERT INTO capture_photos (entry_id, position, path, sha256) \
         SELECT ?1, coalesce(max(position) + 1, 0), ?2, ?3 FROM capture_photos \
         WHERE entry_id = ?1",
    )
    .bind(entry)
    .bind(&photo.path)
    .bind(&photo.sha256)
    .execute(db)
    .await
    .map_err(Error::constraint(ENTITY))?;
    Ok(())
}

/// The stored paths of the entry's photos in order.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn photos<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    entry: IntakeId,
) -> Result<Vec<String>, Error> {
    Ok(
        sqlx::query_scalar("SELECT path FROM capture_photos WHERE entry_id = ? ORDER BY position")
            .bind(entry)
            .fetch_all(db)
            .await?,
    )
}

/// The entry's stored photos in order.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn photo_records<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    entry: IntakeId,
) -> Result<Vec<StoredPhoto>, Error> {
    Ok(sqlx::query_as(
        "SELECT path, sha256 FROM capture_photos WHERE entry_id = ? ORDER BY position",
    )
    .bind(entry)
    .fetch_all(db)
    .await?)
}

/// Records the SHA-256 of a stored photo of the entry.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn set_photo_sha256<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    entry: IntakeId,
    path: &str,
    sha256: &str,
) -> Result<(), Error> {
    sqlx::query("UPDATE capture_photos SET sha256 = ? WHERE entry_id = ? AND path = ?")
        .bind(sha256)
        .bind(entry)
        .bind(path)
        .execute(db)
        .await?;
    Ok(())
}

/// Deletes the records of the entry's photos.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn delete_photos<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    entry: IntakeId,
) -> Result<(), Error> {
    sqlx::query("DELETE FROM capture_photos WHERE entry_id = ?")
        .bind(entry)
        .execute(db)
        .await?;
    Ok(())
}

/// The files of the entry's audiobook folder with their SHA-256s as last recorded, in path order.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn folder_files<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    entry: IntakeId,
) -> Result<Vec<(String, String)>, Error> {
    Ok(
        sqlx::query_as("SELECT path, sha256 FROM intake_files WHERE entry_id = ? ORDER BY path")
            .bind(entry)
            .fetch_all(db)
            .await?,
    )
}

/// Replaces the recorded files of the entry's audiobook folder, each path with its SHA-256.
///
/// # Errors
///
/// Returns [`Error::BrokenReference`] when the entry does not exist, and [`Error::Database`] when a
/// query fails.
pub async fn set_folder_files(
    conn: &mut SqliteConnection,
    entry: IntakeId,
    files: &[(String, String)],
) -> Result<(), Error> {
    let mut tx = conn.begin().await?;
    sqlx::query("DELETE FROM intake_files WHERE entry_id = ?")
        .bind(entry)
        .execute(&mut *tx)
        .await?;
    for (path, sha256) in files {
        sqlx::query("INSERT INTO intake_files (entry_id, path, sha256) VALUES (?, ?, ?)")
            .bind(entry)
            .bind(path)
            .bind(sha256)
            .execute(&mut *tx)
            .await
            .map_err(Error::constraint(ENTITY))?;
    }
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::store::memory;

    const SHA256: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

    fn inbox(path: &str) -> IntakeEntry {
        IntakeEntry {
            origin: IntakeOrigin::Inbox {
                path: path.into(),
                sha256: SHA256.into(),
            },
            status: IntakeStatus::Pending,
            proposal: None,
            error: None,
        }
    }

    fn capture(uuid: Uuid) -> IntakeEntry {
        IntakeEntry {
            origin: IntakeOrigin::Capture {
                uuid,
                payload: json!({"isbn": "9780199675340"}),
            },
            status: IntakeStatus::Review,
            proposal: Some(json!({"title": "The Poetic Edda"})),
            error: Some("no match".into()),
        }
    }

    #[tokio::test]
    async fn entries_round_trip_and_change_state() {
        let pool = memory().await;
        let capture = capture(Uuid::new_v4());
        let first = create(&pool, &inbox("/inbox/a.pdf")).await.unwrap();
        let second = create(&pool, &capture).await.unwrap();
        let stored = get(&pool, second).await.unwrap().unwrap();
        assert_eq!((stored.id, &stored.entry), (second, &capture));

        let proposal = json!({"work": "Edda Sæmundar"});
        set_state(
            &pool,
            first,
            IntakeStatus::Identified,
            Some(&proposal),
            None,
        )
        .await
        .unwrap();
        let identified = IntakeEntry {
            status: IntakeStatus::Identified,
            proposal: Some(proposal),
            ..inbox("/inbox/a.pdf")
        };
        let entries = |status| {
            let pool = pool.clone();
            async move {
                list(&pool, status)
                    .await
                    .unwrap()
                    .into_iter()
                    .map(|stored| stored.entry)
                    .collect::<Vec<_>>()
            }
        };
        assert_eq!(entries(None).await, [identified.clone(), capture.clone()]);
        assert_eq!(entries(Some(IntakeStatus::Identified)).await, [identified]);
        assert_eq!(entries(Some(IntakeStatus::Rejected)).await, []);

        delete(&pool, first).await.unwrap();
        assert_eq!(get(&pool, first).await.unwrap(), None);
    }

    #[tokio::test]
    async fn a_capture_uuid_is_recorded_once_with_its_photos() {
        let pool = memory().await;
        let uuid = Uuid::new_v4();
        let photos_of = ["front.jpg".to_owned(), "back.jpg".to_owned()];
        let stored: Vec<StoredPhoto> = photos_of
            .iter()
            .map(|path| StoredPhoto {
                path: path.clone(),
                sha256: Some(SHA256.into()),
            })
            .collect();
        let id = create_capture(&mut pool.acquire().await.unwrap(), &capture(uuid), &stored)
            .await
            .unwrap();
        assert!(matches!(
            create_capture(&mut pool.acquire().await.unwrap(), &capture(uuid), &[]).await,
            Err(Error::Conflict { .. })
        ));
        assert_eq!(
            (
                capture_id(&pool, uuid).await.unwrap(),
                capture_id(&pool, Uuid::new_v4()).await.unwrap(),
                photos(&pool, id).await.unwrap(),
                list(&pool, None).await.unwrap().len(),
            ),
            (Some(id), None, photos_of.to_vec(), 1)
        );
        set_photo_sha256(&pool, id, "back.jpg", "0").await.unwrap();
        assert_eq!(
            photo_records(&pool, id)
                .await
                .unwrap()
                .into_iter()
                .map(|photo| photo.sha256.unwrap())
                .collect::<Vec<_>>(),
            [SHA256, "0"]
        );
        delete_photos(&pool, id).await.unwrap();
        assert_eq!(photo_records(&pool, id).await.unwrap(), []);
        delete(&pool, id).await.unwrap();
        assert_eq!(photos(&pool, id).await.unwrap(), Vec::<String>::new());
    }

    #[tokio::test]
    async fn a_file_is_recorded_by_its_path_or_digest_until_applied() {
        let pool = memory().await;
        let id = create(&pool, &inbox("/inbox/a.pdf")).await.unwrap();
        let other = "0".repeat(64);
        let cases = [
            ("/inbox/a.pdf", other.as_str(), true),
            ("/inbox/b.pdf", SHA256, true),
            ("/inbox/b.pdf", other.as_str(), false),
        ];
        for (path, sha256, expected) in cases {
            assert_eq!(
                is_recorded(&pool, path, sha256).await.unwrap(),
                expected,
                "{path}"
            );
        }
        set_state(&pool, id, IntakeStatus::Applied, None, None)
            .await
            .unwrap();
        for (path, sha256) in [("/inbox/a.pdf", other.as_str()), ("/inbox/b.pdf", SHA256)] {
            assert!(!is_recorded(&pool, path, sha256).await.unwrap(), "{path}");
        }
    }

    #[tokio::test]
    async fn settle_changes_only_a_pending_entry() {
        let pool = memory().await;
        let pending = create(&pool, &inbox("/inbox/a.pdf")).await.unwrap();
        let uuid = Uuid::new_v4();
        let reviewed = create(&pool, &capture(uuid)).await.unwrap();
        let proposal = json!({"work": "Edda"});
        let settled = (
            settle(&pool, pending, IntakeStatus::Review, Some(&proposal), None)
                .await
                .unwrap(),
            settle(&pool, reviewed, IntakeStatus::Pending, None, Some("x"))
                .await
                .unwrap(),
            settle(&pool, IntakeId(9), IntakeStatus::Review, None, None)
                .await
                .unwrap(),
        );
        let entry = |id| {
            let pool = pool.clone();
            async move { get(&pool, id).await.unwrap().unwrap().entry }
        };
        assert_eq!(
            (settled, entry(pending).await, entry(reviewed).await),
            (
                (true, false, false),
                IntakeEntry {
                    status: IntakeStatus::Review,
                    proposal: Some(proposal),
                    ..inbox("/inbox/a.pdf")
                },
                capture(uuid),
            )
        );
    }

    #[tokio::test]
    async fn missing_entries_are_errors() {
        let pool = memory().await;
        let missing = IntakeId(9);
        assert!(matches!(
            set_state(&pool, missing, IntakeStatus::Rejected, None, None).await,
            Err(Error::NotFound { .. })
        ));
        assert!(matches!(
            delete(&pool, missing).await,
            Err(Error::NotFound { .. })
        ));
        let photo = StoredPhoto {
            path: "a.jpg".into(),
            sha256: None,
        };
        assert!(matches!(
            add_photo(&pool, missing, &photo).await,
            Err(Error::BrokenReference { .. })
        ));
    }
}
