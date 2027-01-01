use std::collections::HashMap;

use sqlx::types::Json;
use sqlx::{Executor, FromRow, Sqlite, SqlitePool};

use super::Error;
use crate::core::model::kosync::Progress;

#[derive(FromRow)]
struct UserProgressRow {
    username: String,
    document: String,
    progress: String,
    percentage: f64,
    device: String,
    device_id: String,
    timestamp: i64,
}

#[derive(FromRow)]
struct ProgressRow {
    document: String,
    progress: String,
    percentage: f64,
    device: String,
    device_id: String,
    timestamp: i64,
}

/// Adds a sync account with the key that `KOReader` sends for its password.
///
/// # Errors
///
/// Returns [`Error::Conflict`] when the username is taken, and [`Error::Database`] when a query
/// fails.
pub async fn add_user(pool: &SqlitePool, username: &str, password_hash: &str) -> Result<(), Error> {
    sqlx::query("INSERT INTO kosync_users (username, password_hash) VALUES (?, ?)")
        .bind(username)
        .bind(password_hash)
        .execute(pool)
        .await
        .map_err(Error::constraint("kosync user"))?;
    Ok(())
}

/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn password_hash(pool: &SqlitePool, username: &str) -> Result<Option<String>, Error> {
    Ok(
        sqlx::query_scalar("SELECT password_hash FROM kosync_users WHERE username = ?")
            .bind(username)
            .fetch_optional(pool)
            .await?,
    )
}

/// Records the user's latest position in a document, replacing the previous one.
///
/// # Errors
///
/// Returns [`Error::BrokenReference`] when the user does not exist, and [`Error::Database`] when a
/// query fails.
pub async fn put_progress(
    pool: &SqlitePool,
    username: &str,
    progress: &Progress,
) -> Result<(), Error> {
    sqlx::query(
        "INSERT INTO kosync_progress (username, document, progress, percentage, device, \
         device_id, timestamp) VALUES (?, ?, ?, ?, ?, ?, ?) \
         ON CONFLICT (username, document) DO UPDATE SET progress = excluded.progress, \
         percentage = excluded.percentage, device = excluded.device, \
         device_id = excluded.device_id, timestamp = excluded.timestamp",
    )
    .bind(username)
    .bind(&progress.document)
    .bind(&progress.progress)
    .bind(progress.percentage)
    .bind(&progress.device)
    .bind(&progress.device_id)
    .bind(progress.timestamp)
    .execute(pool)
    .await
    .map_err(Error::constraint("kosync user"))?;
    Ok(())
}

/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn progress(
    pool: &SqlitePool,
    username: &str,
    document: &str,
) -> Result<Option<Progress>, Error> {
    let row = sqlx::query_as::<_, ProgressRow>(
        "SELECT document, progress, percentage, device, device_id, timestamp \
         FROM kosync_progress WHERE username = ? AND document = ?",
    )
    .bind(username)
    .bind(document)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|row| Progress {
        document: row.document,
        progress: row.progress,
        percentage: row.percentage,
        device: row.device,
        device_id: row.device_id,
        timestamp: row.timestamp,
    }))
}

/// Every user's latest position in a document, in order of username.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn progress_of_document(
    pool: &SqlitePool,
    document: &str,
) -> Result<Vec<(String, Progress)>, Error> {
    let rows = sqlx::query_as::<_, UserProgressRow>(
        "SELECT username, document, progress, percentage, device, device_id, timestamp \
         FROM kosync_progress WHERE document = ? ORDER BY username",
    )
    .bind(document)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let progress = Progress {
                document: row.document,
                progress: row.progress,
                percentage: row.percentage,
                device: row.device,
                device_id: row.device_id,
                timestamp: row.timestamp,
            };
            (row.username, progress)
        })
        .collect())
}

/// The latest position that any user reported in each of the documents, under each document
/// that has one.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn latest_of_documents<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    documents: &[String],
) -> Result<HashMap<String, Progress>, Error> {
    let rows = sqlx::query_as::<_, ProgressRow>(
        "SELECT document, progress, percentage, device, device_id, timestamp \
         FROM kosync_progress WHERE document IN (SELECT value FROM json_each(?)) \
         ORDER BY timestamp DESC, username",
    )
    .bind(Json(documents))
    .fetch_all(db)
    .await?;
    let mut latest = HashMap::new();
    for row in rows {
        latest.entry(row.document.clone()).or_insert(Progress {
            document: row.document,
            progress: row.progress,
            percentage: row.percentage,
            device: row.device,
            device_id: row.device_id,
            timestamp: row.timestamp,
        });
    }
    Ok(latest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::memory;

    fn position(percentage: f64, timestamp: i64) -> Progress {
        Progress {
            document: "0b2e7c1f".into(),
            progress: "/body/DocFragment[12]/body/p[3]/text().0".into(),
            percentage,
            device: "Kobo".into(),
            device_id: "A1B2".into(),
            timestamp,
        }
    }

    #[tokio::test]
    async fn users_are_unique_and_keep_their_key() {
        let pool = memory().await;
        add_user(&pool, "reader", "5f4dcc3b").await.unwrap();
        assert!(matches!(
            add_user(&pool, "reader", "other").await,
            Err(Error::Conflict { .. })
        ));
        assert_eq!(
            (
                password_hash(&pool, "reader").await.unwrap(),
                password_hash(&pool, "nobody").await.unwrap()
            ),
            (Some("5f4dcc3b".into()), None)
        );
    }

    #[tokio::test]
    async fn the_latest_progress_replaces_the_previous() {
        let pool = memory().await;
        add_user(&pool, "reader", "5f4dcc3b").await.unwrap();
        put_progress(&pool, "reader", &position(0.25, 1_700_000_000))
            .await
            .unwrap();
        put_progress(&pool, "reader", &position(0.5, 1_700_000_600))
            .await
            .unwrap();
        assert_eq!(
            (
                progress(&pool, "reader", "0b2e7c1f").await.unwrap(),
                progress(&pool, "reader", "other").await.unwrap()
            ),
            (Some(position(0.5, 1_700_000_600)), None)
        );
        assert!(matches!(
            put_progress(&pool, "nobody", &position(0.1, 1)).await,
            Err(Error::BrokenReference { .. })
        ));
    }
}
