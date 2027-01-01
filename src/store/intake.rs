use serde_json::Value;
use sqlx::sqlite::SqliteRow;
use sqlx::types::Json;
use sqlx::{FromRow, Row, SqlitePool};
use time::OffsetDateTime;

use super::Error;
use crate::core::model::intake::{
    IntakeEntry, IntakeId, IntakeOrigin, IntakeStatus, StoredIntakeEntry,
};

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
            },
            IntakeSource::Capture => IntakeOrigin::Capture {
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
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
        }))
    }
}

/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn create(pool: &SqlitePool, entry: &IntakeEntry) -> Result<IntakeId, Error> {
    let (source, path, payload) = match &entry.origin {
        IntakeOrigin::Inbox { path } => (IntakeSource::Inbox, Some(path.as_str()), None),
        IntakeOrigin::Capture { payload } => (IntakeSource::Capture, None, Some(Json(payload))),
    };
    let now = OffsetDateTime::now_utc();
    Ok(sqlx::query_scalar(
        "INSERT INTO intake_entries (source, path, payload, status, proposal, error, created_at, \
         updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
    )
    .bind(source)
    .bind(path)
    .bind(payload)
    .bind(entry.status)
    .bind(entry.proposal.as_ref().map(Json))
    .bind(&entry.error)
    .bind(now)
    .bind(now)
    .fetch_one(pool)
    .await?)
}

/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn get(pool: &SqlitePool, id: IntakeId) -> Result<Option<StoredIntakeEntry>, Error> {
    let row = sqlx::query_as::<_, EntryRow>(
        "SELECT id, source, path, payload, status, proposal, error, created_at, updated_at \
         FROM intake_entries WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|row| row.0))
}

/// The entries with `status`, or every entry, oldest first.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn list(
    pool: &SqlitePool,
    status: Option<IntakeStatus>,
) -> Result<Vec<StoredIntakeEntry>, Error> {
    let rows = sqlx::query_as::<_, EntryRow>(
        "SELECT id, source, path, payload, status, proposal, error, created_at, updated_at \
         FROM intake_entries WHERE ?1 IS NULL OR status = ?1 ORDER BY id",
    )
    .bind(status)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|row| row.0).collect())
}

/// Sets the entry's status, proposal, and error, and records the time of the change.
///
/// # Errors
///
/// Returns [`Error::NotFound`] when no entry has the id, and [`Error::Database`] when a query
/// fails.
pub async fn set_state(
    pool: &SqlitePool,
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
    .execute(pool)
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
pub async fn delete(pool: &SqlitePool, id: IntakeId) -> Result<(), Error> {
    let deleted = sqlx::query("DELETE FROM intake_entries WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    if deleted.rows_affected() == 0 {
        return Err(Error::not_found(ENTITY, &id.0));
    }
    Ok(())
}

/// Appends the stored path of a photo to a capture entry.
///
/// # Errors
///
/// Returns [`Error::BrokenReference`] when the entry does not exist, and [`Error::Database`] when a
/// query fails.
pub async fn add_photo(pool: &SqlitePool, entry: IntakeId, path: &str) -> Result<(), Error> {
    sqlx::query(
        "INSERT INTO capture_photos (entry_id, position, path) \
         SELECT ?1, coalesce(max(position) + 1, 0), ?2 FROM capture_photos WHERE entry_id = ?1",
    )
    .bind(entry)
    .bind(path)
    .execute(pool)
    .await
    .map_err(Error::constraint(ENTITY))?;
    Ok(())
}

/// The stored paths of the entry's photos in order.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn photos(pool: &SqlitePool, entry: IntakeId) -> Result<Vec<String>, Error> {
    Ok(
        sqlx::query_scalar("SELECT path FROM capture_photos WHERE entry_id = ? ORDER BY position")
            .bind(entry)
            .fetch_all(pool)
            .await?,
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::store::memory;

    fn inbox(path: &str) -> IntakeEntry {
        IntakeEntry {
            origin: IntakeOrigin::Inbox { path: path.into() },
            status: IntakeStatus::Pending,
            proposal: None,
            error: None,
        }
    }

    #[tokio::test]
    async fn entries_round_trip_and_change_state() {
        let pool = memory().await;
        let capture = IntakeEntry {
            origin: IntakeOrigin::Capture {
                payload: json!({"id": "5f0c", "isbn": "9780199675340"}),
            },
            status: IntakeStatus::Review,
            proposal: Some(json!({"title": "The Poetic Edda"})),
            error: Some("no match".into()),
        };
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
    async fn photos_are_kept_in_order() {
        let pool = memory().await;
        let entry = create(&pool, &inbox("/inbox/a.pdf")).await.unwrap();
        for path in ["front.jpg", "back.jpg"] {
            add_photo(&pool, entry, path).await.unwrap();
        }
        assert_eq!(
            photos(&pool, entry).await.unwrap(),
            ["front.jpg", "back.jpg"]
        );
        delete(&pool, entry).await.unwrap();
        assert_eq!(photos(&pool, entry).await.unwrap(), Vec::<String>::new());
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
        assert!(matches!(
            add_photo(&pool, missing, "a.jpg").await,
            Err(Error::BrokenReference { .. })
        ));
    }
}
