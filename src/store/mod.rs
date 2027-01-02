//! The SQLite catalogue: the connection pool, the embedded migrations, and one repository per
//! aggregate.

pub mod agents;
pub mod bulk;
pub mod checks;
pub mod editions;
pub mod intake;
pub mod items;
pub mod kosync;
pub mod library;
pub mod publications;
pub mod search;
pub mod subjects;
#[cfg(test)]
mod testing;
pub mod works;

use std::path::{Path, PathBuf};

use sqlx::migrate::{MigrateError, Migrator};
use sqlx::pool::PoolConnection;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode};
use sqlx::{Sqlite, SqlitePool};

use crate::core::fields::FieldError;

static MIGRATOR: Migrator = sqlx::migrate!();

/// A failure of the catalogue database.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("opening the database {path}")]
    Open { path: PathBuf, source: sqlx::Error },

    #[error("migrating the database")]
    Migrate(#[from] MigrateError),

    #[error("querying the database")]
    Database(#[source] sqlx::Error),

    #[error("the {entity} {id} does not exist")]
    NotFound { entity: &'static str, id: String },

    #[error("the change conflicts with a stored {entity}")]
    Conflict { entity: &'static str },

    #[error("the change would leave a reference to a missing {entity}")]
    BrokenReference { entity: &'static str },

    #[error("the change breaks a rule of the {entity}")]
    Invalid { entity: &'static str },

    #[error("invalid user fields")]
    Fields(#[from] FieldError),
}

impl From<sqlx::Error> for Error {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

impl Error {
    /// Maps a unique-constraint violation to [`Error::Conflict`], a foreign-key violation to
    /// [`Error::BrokenReference`], and a check-constraint violation to [`Error::Invalid`].
    fn constraint(entity: &'static str) -> impl FnOnce(sqlx::Error) -> Self {
        move |error| match &error {
            sqlx::Error::Database(database) if database.is_unique_violation() => {
                Self::Conflict { entity }
            }
            sqlx::Error::Database(database) if database.is_foreign_key_violation() => {
                Self::BrokenReference { entity }
            }
            sqlx::Error::Database(database) if database.is_check_violation() => {
                Self::Invalid { entity }
            }
            _ => Self::Database(error),
        }
    }

    fn not_found(entity: &'static str, id: &dyn std::fmt::Display) -> Self {
        Self::NotFound {
            entity,
            id: id.to_string(),
        }
    }
}

/// Opens the database at `path` in WAL mode with foreign keys enforced, creating the file when
/// `create` is set, and applies every pending migration.
///
/// # Errors
///
/// Returns [`Error::Open`] when the file cannot be opened or created, and [`Error::Migrate`] when a
/// migration fails.
pub async fn open(path: &Path, create: bool) -> Result<SqlitePool, Error> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(create)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true);
    let pool = SqlitePool::connect_with(options)
        .await
        .map_err(|source| Error::Open {
            path: path.to_owned(),
            source,
        })?;
    MIGRATOR.run(&pool).await?;
    Ok(pool)
}

/// A connection of the pool, for the repository functions that run several statements.
///
/// # Errors
///
/// Returns [`Error::Database`] when no connection can be opened.
pub async fn acquire(pool: &SqlitePool) -> Result<PoolConnection<Sqlite>, Error> {
    Ok(pool.acquire().await?)
}

/// Opens a migrated in-memory database on one connection, which every query shares.
#[cfg(test)]
pub(crate) async fn memory() -> SqlitePool {
    let options = SqliteConnectOptions::new()
        .in_memory(true)
        .foreign_keys(true);
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .unwrap();
    MIGRATOR.run(&pool).await.unwrap();
    pool
}

/// One page of a list and the count of entries in the whole list.
#[derive(Debug, Clone, PartialEq)]
pub struct Page<T> {
    pub total: u32,
    pub entries: Vec<T>,
}

impl<T> Page<T> {
    fn empty() -> Self {
        Self {
            total: 0,
            entries: Vec::new(),
        }
    }
}

type Transaction<'a> = sqlx::Transaction<'a, sqlx::Sqlite>;

/// Converts a list index or a size to SQLite's integer type, whose range no list or file
/// reaches.
fn integer(value: impl TryInto<i64>) -> i64 {
    value.try_into().unwrap_or(i64::MAX)
}

/// A row of `work_contributions` or `edition_contributions`.
#[derive(sqlx::FromRow)]
struct ContributionRow {
    agent_id: crate::core::model::agent::AgentId,
    role: crate::core::model::role::Role,
}

impl From<ContributionRow> for crate::core::model::contribution::Contribution {
    fn from(row: ContributionRow) -> Self {
        Self {
            agent: row.agent_id,
            role: row.role,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn open_creates_and_migrates_a_database_file_and_reopens_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("catalog.db");
        assert!(matches!(open(&path, false).await, Err(Error::Open { .. })));

        let pool = open(&path, true).await.unwrap();
        let (journal, foreign_keys): (String, i64) = (
            sqlx::query_scalar("PRAGMA journal_mode")
                .fetch_one(&pool)
                .await
                .unwrap(),
            sqlx::query_scalar("PRAGMA foreign_keys")
                .fetch_one(&pool)
                .await
                .unwrap(),
        );
        assert_eq!((journal.as_str(), foreign_keys), ("wal", 1));
        pool.close().await;

        let pool = open(&path, false).await.unwrap();
        let applied: i64 = sqlx::query_scalar("SELECT count(*) FROM _sqlx_migrations")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(applied, i64::try_from(MIGRATOR.iter().count()).unwrap());
    }

    #[tokio::test]
    async fn migration_5_makes_every_work_not_read_but_those_reading_read_or_abandoned() {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(SqliteConnectOptions::new().in_memory(true))
            .await
            .unwrap();
        for sql in [
            include_str!("../../migrations/0001_init.sql"),
            include_str!("../../migrations/0002_intake_keys.sql"),
            include_str!("../../migrations/0003_edition_covers.sql"),
            include_str!("../../migrations/0004_library.sql"),
        ] {
            sqlx::raw_sql(sql).execute(&pool).await.unwrap();
        }
        sqlx::raw_sql(
            "INSERT INTO works (preferred_title, work_type, reading_status, reading_started, \
             reading_finished) VALUES \
             ('none', 'monograph', NULL, NULL, NULL), \
             ('want', 'monograph', 'want', '2026-01-02', NULL), \
             ('reading', 'monograph', 'reading', '2026-01-02', NULL), \
             ('read', 'monograph', 'read', '2026-01-02', '2026-02-03'), \
             ('abandoned', 'monograph', 'abandoned', NULL, NULL)",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::raw_sql(include_str!("../../migrations/0005_reading_not_read.sql"))
            .execute(&pool)
            .await
            .unwrap();
        let rows: Vec<(String, String, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT preferred_title, reading_status, reading_started, reading_finished \
             FROM works ORDER BY id",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        let text = |value: &str| Some(value.to_owned());
        assert_eq!(
            rows,
            [
                ("none".into(), "not_read".into(), None, None),
                ("want".into(), "not_read".into(), None, None),
                ("reading".into(), "reading".into(), text("2026-01-02"), None),
                (
                    "read".into(),
                    "read".into(),
                    text("2026-01-02"),
                    text("2026-02-03")
                ),
                ("abandoned".into(), "abandoned".into(), None, None),
            ]
        );
        let refused = [
            "INSERT INTO works (preferred_title, work_type, reading_status) \
             VALUES ('x', 'monograph', NULL)",
            "INSERT INTO works (preferred_title, work_type, reading_started) \
             VALUES ('x', 'monograph', '2026-01-02')",
        ];
        for sql in refused {
            assert!(sqlx::raw_sql(sql).execute(&pool).await.is_err(), "{sql}");
        }
    }

    #[tokio::test]
    async fn migrations_create_every_table_from_empty() {
        let pool = memory().await;
        let tables: Vec<String> = sqlx::query_scalar(
            "SELECT name FROM sqlite_schema WHERE type = 'table' \
             AND name NOT LIKE '\\_%' ESCAPE '\\' \
             AND name NOT LIKE 'work_search_%' ORDER BY name",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(
            tables,
            [
                "agent_aliases",
                "agent_links",
                "agents",
                "bulk_operations",
                "capture_photos",
                "edition_classifications",
                "edition_contributions",
                "edition_identifiers",
                "edition_parts",
                "editions",
                "file_checks",
                "intake_entries",
                "intake_files",
                "item_files",
                "item_location",
                "items",
                "kosync_progress",
                "kosync_users",
                "loans",
                "locations",
                "subjects",
                "work_contributions",
                "work_relations",
                "work_search",
                "work_subjects",
                "work_titles",
                "works",
            ]
        );
    }
}
