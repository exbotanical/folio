//! The results of the file checks, one per SHA-256 of the checked content and check name.

use sqlx::{Executor, FromRow, Sqlite};
use time::OffsetDateTime;

use super::Error;

/// How a check ended for one file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(rename_all = "snake_case")]
pub enum Outcome {
    /// The check found nothing.
    Clean,
    /// The check found something, which its detail names.
    Found,
    /// The check did not run to the end; its detail is the error.
    Error,
}

/// A stored check result.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct CheckResult {
    pub outcome: Outcome,
    /// The finding of a found result, or the error of a failed run.
    pub detail: Option<String>,
    /// A condition of the run that does not block the result.
    pub warning: Option<String>,
}

/// The result of the check `name` for the content with `sha256`.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn get<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    sha256: &str,
    name: &str,
) -> Result<Option<CheckResult>, Error> {
    Ok(sqlx::query_as(
        "SELECT outcome, detail, warning FROM file_checks WHERE sha256 = ? AND name = ?",
    )
    .bind(sha256)
    .bind(name)
    .fetch_optional(db)
    .await?)
}

/// Stores a result, which replaces a stored error and leaves a stored clean or found result
/// unchanged, since those never expire.
///
/// # Errors
///
/// Returns [`Error::Invalid`] for a clean result with a detail or another result without one,
/// and [`Error::Database`] when a query fails.
pub async fn record<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    sha256: &str,
    name: &str,
    result: &CheckResult,
) -> Result<(), Error> {
    sqlx::query(
        "INSERT INTO file_checks (sha256, name, outcome, detail, warning, checked_at) \
         VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT (sha256, name) DO UPDATE SET \
         outcome = excluded.outcome, detail = excluded.detail, warning = excluded.warning, \
         checked_at = excluded.checked_at WHERE file_checks.outcome = 'error'",
    )
    .bind(sha256)
    .bind(name)
    .bind(result.outcome)
    .bind(&result.detail)
    .bind(&result.warning)
    .bind(OffsetDateTime::now_utc())
    .execute(db)
    .await
    .map_err(Error::constraint("check result"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::memory;

    fn result(outcome: Outcome, detail: Option<&str>) -> CheckResult {
        CheckResult {
            outcome,
            detail: detail.map(str::to_owned),
            warning: None,
        }
    }

    #[tokio::test]
    async fn an_error_is_replaced_and_a_final_result_is_kept() {
        let pool = memory().await;
        let error = result(Outcome::Error, Some("clamscan is not installed"));
        let clean = result(Outcome::Clean, None);
        let found = result(Outcome::Found, Some("Eicar-Test-Signature"));
        record(&pool, "a", "malware", &error).await.unwrap();
        record(&pool, "a", "malware", &clean).await.unwrap();
        record(&pool, "a", "malware", &found).await.unwrap();
        record(&pool, "b", "malware", &found).await.unwrap();
        record(&pool, "b", "malware", &error).await.unwrap();
        assert_eq!(
            (
                get(&pool, "a", "malware").await.unwrap(),
                get(&pool, "b", "malware").await.unwrap(),
                get(&pool, "a", "integrity").await.unwrap(),
            ),
            (Some(clean), Some(found), None)
        );
    }

    #[tokio::test]
    async fn a_result_needs_a_detail_unless_it_is_clean() {
        let pool = memory().await;
        for invalid in [
            result(Outcome::Clean, Some("x")),
            result(Outcome::Found, None),
        ] {
            assert!(matches!(
                record(&pool, "a", "malware", &invalid).await,
                Err(Error::Invalid { .. })
            ));
        }
    }
}
