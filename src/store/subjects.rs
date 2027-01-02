use std::collections::{HashMap, HashSet};

use sqlx::types::Json;
use sqlx::{Connection, Executor, FromRow, Sqlite, SqliteConnection, SqlitePool};

use super::{Error, editions, integer, works};
use crate::core::genre::{AssignedSubject, EditionFacts, Forms, Genres};
use crate::core::model::edition::Classification;
use crate::core::model::subject::{AssignmentSource, Subject, WorkSubject};
use crate::core::model::work::{Form, WorkId};

const ENTITY: &str = "subject";

/// The changes that re-evaluating the genre rules made to one work.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RulesApplied {
    /// The count of subjects that the rules assign.
    pub subjects: usize,
    pub form_changed: bool,
}

#[derive(FromRow)]
struct SubjectRow {
    key: String,
    label: String,
    parent_key: Option<String>,
}

#[derive(FromRow)]
struct WorkSubjectRow {
    work_id: WorkId,
    subject_key: String,
    label: String,
    source: AssignmentSource,
    evidence: Option<Json<Classification>>,
}

/// Makes the stored tree match the configured one. Rule assignments to removed nodes are
/// dropped; a removed node with a manual assignment is an error, and nothing changes.
///
/// # Errors
///
/// Returns [`Error::BrokenReference`] when a removed node has a manual assignment, and
/// [`Error::Database`] when a query fails.
pub async fn sync(pool: &SqlitePool, genres: &Genres) -> Result<(), Error> {
    let mut tx = pool.begin().await?;
    for (position, rule) in genres.iter().enumerate() {
        sqlx::query(
            "INSERT INTO subjects (key, label, parent_key, position) VALUES (?, ?, ?, ?) \
             ON CONFLICT (key) DO UPDATE SET label = excluded.label, \
             parent_key = excluded.parent_key, position = excluded.position",
        )
        .bind(&rule.key)
        .bind(&rule.label)
        .bind(rule.parent())
        .bind(integer(position))
        .execute(&mut *tx)
        .await?;
    }
    let configured: HashSet<&str> = genres.iter().map(|rule| rule.key.as_str()).collect();
    let stored: Vec<String> = sqlx::query_scalar("SELECT key FROM subjects")
        .fetch_all(&mut *tx)
        .await?;
    let mut removed: Vec<String> = stored
        .into_iter()
        .filter(|key| !configured.contains(key.as_str()))
        .collect();
    // A child's key extends its parent's, so the longest keys go first.
    removed.sort_by_key(|key| std::cmp::Reverse(key.len()));
    for key in &removed {
        sqlx::query("DELETE FROM work_subjects WHERE subject_key = ? AND source = 'rule'")
            .bind(key)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM subjects WHERE key = ?")
            .bind(key)
            .execute(&mut *tx)
            .await
            .map_err(Error::constraint(ENTITY))?;
    }
    tx.commit().await?;
    Ok(())
}

/// The stored tree, with each parent before its children.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn list(pool: &SqlitePool) -> Result<Vec<Subject>, Error> {
    let rows = sqlx::query_as::<_, SubjectRow>(
        "SELECT key, label, parent_key FROM subjects ORDER BY position",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| Subject {
            key: row.key,
            label: row.label,
            parent: row.parent_key,
        })
        .collect())
}

/// The work's subjects in tree order.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn of_work<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    work: WorkId,
) -> Result<Vec<WorkSubject>, Error> {
    Ok(of_works(db, &[work])
        .await?
        .remove(&work)
        .unwrap_or_default())
}

/// The subjects of each of the works in tree order, under each work that has any.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn of_works<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    works: &[WorkId],
) -> Result<HashMap<WorkId, Vec<WorkSubject>>, Error> {
    let rows = sqlx::query_as::<_, WorkSubjectRow>(
        "SELECT work_id, subject_key, label, source, evidence FROM work_subjects \
         JOIN subjects ON subjects.key = work_subjects.subject_key \
         WHERE work_id IN (SELECT value FROM json_each(?)) ORDER BY subjects.position",
    )
    .bind(Json(works))
    .fetch_all(db)
    .await?;
    let mut subjects: HashMap<WorkId, Vec<WorkSubject>> = HashMap::new();
    for row in rows {
        subjects.entry(row.work_id).or_default().push(WorkSubject {
            key: row.subject_key,
            label: row.label,
            source: row.source,
            evidence: row.evidence.map(|evidence| evidence.0),
        });
    }
    Ok(subjects)
}

/// Assigns a subject by hand, which turns a rule assignment of it into a manual one.
///
/// # Errors
///
/// Returns [`Error::BrokenReference`] when the work or the subject does not exist, and
/// [`Error::Database`] when a query fails.
pub async fn assign<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    work: WorkId,
    key: &str,
) -> Result<(), Error> {
    sqlx::query(
        "INSERT INTO work_subjects (work_id, subject_key, source) VALUES (?, ?, 'manual') \
         ON CONFLICT (work_id, subject_key) DO UPDATE SET source = 'manual', evidence = NULL",
    )
    .bind(work)
    .bind(key)
    .execute(db)
    .await
    .map_err(Error::constraint(ENTITY))?;
    Ok(())
}

/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn unassign(pool: &SqlitePool, work: WorkId, key: &str) -> Result<(), Error> {
    sqlx::query("DELETE FROM work_subjects WHERE work_id = ? AND subject_key = ?")
        .bind(work)
        .bind(key)
        .execute(pool)
        .await?;
    Ok(())
}

/// Replaces the work's rule assignments with `assigned`, each with its evidence, keeping its
/// manual assignments.
///
/// # Errors
///
/// Returns [`Error::BrokenReference`] when the work or a subject does not exist, and
/// [`Error::Database`] when a query fails.
pub async fn replace_rule_assignments(
    conn: &mut SqliteConnection,
    work: WorkId,
    assigned: &[AssignedSubject<'_>],
) -> Result<(), Error> {
    let mut tx = conn.begin().await?;
    sqlx::query("DELETE FROM work_subjects WHERE work_id = ? AND source = 'rule'")
        .bind(work)
        .execute(&mut *tx)
        .await?;
    for subject in assigned {
        sqlx::query(
            "INSERT INTO work_subjects (work_id, subject_key, source, evidence) \
             VALUES (?, ?, 'rule', ?) ON CONFLICT DO NOTHING",
        )
        .bind(work)
        .bind(subject.key)
        .bind(Json(&subject.evidence))
        .execute(&mut *tx)
        .await
        .map_err(Error::constraint(ENTITY))?;
    }
    tx.commit().await?;
    Ok(())
}

/// Replaces the work's manual assignments with `keys`. A key that the rules assigned becomes a
/// manual assignment; the other rule assignments are kept.
///
/// # Errors
///
/// Returns [`Error::BrokenReference`] when the work or a subject does not exist, and
/// [`Error::Database`] when a query fails; nothing changes in either case.
pub async fn replace_manual_assignments(
    conn: &mut SqliteConnection,
    work: WorkId,
    keys: &[String],
) -> Result<(), Error> {
    let mut tx = conn.begin().await?;
    sqlx::query("DELETE FROM work_subjects WHERE work_id = ? AND source = 'manual'")
        .bind(work)
        .execute(&mut *tx)
        .await?;
    for key in keys {
        assign(&mut *tx, work, key).await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Replaces the work's rule subjects with those that its stored classifications match, and sets
/// its form from them and its editions' page count unless a person chose the form; each rule
/// assignment keeps the classification that made it.
///
/// # Errors
///
/// Returns [`Error::BrokenReference`] when a matched subject is not stored, and
/// [`Error::Database`] when a query fails.
pub async fn apply_rules(
    conn: &mut SqliteConnection,
    genres: &Genres,
    forms: &Forms,
    id: WorkId,
) -> Result<RulesApplied, Error> {
    let classifications = editions::classifications_of_work(&mut *conn, id).await?;
    let assigned = genres.assign(&classifications);
    replace_rule_assignments(&mut *conn, id, &assigned).await?;
    let subjects = assigned.len();
    let facts = EditionFacts {
        pages: editions::pages_of_work(&mut *conn, id).await?,
    };
    let unchanged = RulesApplied {
        subjects,
        form_changed: false,
    };
    let Some(work) = works::get(&mut *conn, id).await? else {
        return Ok(unchanged);
    };
    if work
        .form
        .as_ref()
        .is_some_and(|form| form.source == AssignmentSource::Manual)
    {
        return Ok(unchanged);
    }
    let form = forms
        .choose(work.work_type, &classifications, facts)
        .map(|chosen| Form {
            key: chosen.key.to_owned(),
            source: AssignmentSource::Rule,
            evidence: chosen.evidence,
        });
    if form == work.form {
        return Ok(unchanged);
    }
    works::set_form(&mut *conn, id, form.as_ref()).await?;
    Ok(RulesApplied {
        subjects,
        form_changed: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fields::FieldDefinitions;
    use crate::core::genre::{GenresEntry, SubjectEntry};
    use crate::core::model::work::{Work, WorkType};
    use crate::store::{memory, works};

    fn genres(keys: &[(&str, &str)]) -> Genres {
        Genres::from_entry(GenresEntry {
            subjects: keys
                .iter()
                .map(|(key, label)| SubjectEntry {
                    key: (*key).into(),
                    label: (*label).into(),
                    lcc: vec![],
                    lcsh: vec![],
                    wikidata: vec![],
                })
                .collect(),
        })
        .unwrap()
    }

    fn subject(key: &str, label: &str, parent: Option<&str>) -> Subject {
        Subject {
            key: key.into(),
            label: label.into(),
            parent: parent.map(Into::into),
        }
    }

    fn assigned(key: &str, label: &str, source: AssignmentSource) -> WorkSubject {
        WorkSubject {
            key: key.into(),
            label: label.into(),
            source,
            evidence: (source == AssignmentSource::Rule).then(|| evidence(key)),
        }
    }

    fn evidence(key: &str) -> Classification {
        Classification {
            scheme: crate::core::model::edition::ClassificationScheme::Lcsh,
            value: key.into(),
            source: None,
        }
    }

    fn rules<'a>(keys: &[&'a str]) -> Vec<AssignedSubject<'a>> {
        keys.iter()
            .map(|key| AssignedSubject {
                key,
                evidence: evidence(key),
            })
            .collect()
    }

    async fn work(pool: &SqlitePool) -> WorkId {
        let work = Work::new("Edda Sæmundar", WorkType::Monograph);
        works::create(
            &mut pool.acquire().await.unwrap(),
            &FieldDefinitions::default(),
            &work,
        )
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn sync_mirrors_the_configured_tree() {
        let pool = memory().await;
        sync(
            &pool,
            &genres(&[
                ("religion", "Religion"),
                ("religion/norse", "Norse"),
                ("poetry", "Poetry"),
            ]),
        )
        .await
        .unwrap();
        sync(
            &pool,
            &genres(&[("poetry", "Verse"), ("religion", "Religion & Myth")]),
        )
        .await
        .unwrap();
        assert_eq!(
            list(&pool).await.unwrap(),
            [
                subject("poetry", "Verse", None),
                subject("religion", "Religion & Myth", None)
            ]
        );
    }

    #[tokio::test]
    async fn assignments_keep_manual_subjects_across_rule_changes() {
        let pool = memory().await;
        let tree = genres(&[
            ("religion", "Religion"),
            ("religion/norse", "Norse"),
            ("poetry", "Poetry"),
        ]);
        sync(&pool, &tree).await.unwrap();
        let id = work(&pool).await;

        replace_rule_assignments(
            &mut pool.acquire().await.unwrap(),
            id,
            &rules(&["religion/norse", "poetry"]),
        )
        .await
        .unwrap();
        assign(&pool, id, "poetry").await.unwrap();
        assign(&pool, id, "religion").await.unwrap();
        replace_rule_assignments(
            &mut pool.acquire().await.unwrap(),
            id,
            &rules(&["religion/norse"]),
        )
        .await
        .unwrap();
        assert_eq!(
            of_work(&pool, id).await.unwrap(),
            [
                assigned("religion", "Religion", AssignmentSource::Manual),
                assigned("religion/norse", "Norse", AssignmentSource::Rule),
                assigned("poetry", "Poetry", AssignmentSource::Manual),
            ]
        );

        unassign(&pool, id, "poetry").await.unwrap();
        sync(&pool, &genres(&[("religion", "Religion")]))
            .await
            .unwrap();
        assert_eq!(
            of_work(&pool, id).await.unwrap(),
            [assigned("religion", "Religion", AssignmentSource::Manual)]
        );
    }

    #[tokio::test]
    async fn removing_a_manually_assigned_node_or_assigning_a_missing_one_is_an_error() {
        let pool = memory().await;
        let tree = genres(&[("religion", "Religion"), ("poetry", "Poetry")]);
        sync(&pool, &tree).await.unwrap();
        let id = work(&pool).await;
        assign(&pool, id, "poetry").await.unwrap();
        assert!(matches!(
            sync(&pool, &genres(&[("religion", "Religion")])).await,
            Err(Error::BrokenReference { .. })
        ));
        assert_eq!(list(&pool).await.unwrap().len(), 2);
        assert!(matches!(
            assign(&pool, id, "missing").await,
            Err(Error::BrokenReference { .. })
        ));
        assert!(matches!(
            replace_rule_assignments(&mut pool.acquire().await.unwrap(), id, &rules(&["missing"]))
                .await,
            Err(Error::BrokenReference { .. })
        ));
    }

    #[tokio::test]
    async fn replacing_manual_assignments_keeps_the_other_rule_assignments() {
        let pool = memory().await;
        let tree = genres(&[
            ("religion", "Religion"),
            ("religion/norse", "Norse"),
            ("poetry", "Poetry"),
        ]);
        sync(&pool, &tree).await.unwrap();
        let id = work(&pool).await;
        let mut conn = pool.acquire().await.unwrap();
        replace_rule_assignments(&mut conn, id, &rules(&["religion/norse", "poetry"]))
            .await
            .unwrap();
        assign(&mut *conn, id, "religion").await.unwrap();

        let keys = ["poetry".to_owned()];
        replace_manual_assignments(&mut conn, id, &keys)
            .await
            .unwrap();
        let replaced = of_work(&mut *conn, id).await.unwrap();
        let missing = ["religion".to_owned(), "missing".to_owned()];
        let refused = replace_manual_assignments(&mut conn, id, &missing).await;
        assert!(matches!(refused, Err(Error::BrokenReference { .. })));
        assert_eq!(
            (replaced, of_work(&mut *conn, id).await.unwrap()),
            (
                vec![
                    assigned("religion/norse", "Norse", AssignmentSource::Rule),
                    assigned("poetry", "Poetry", AssignmentSource::Manual),
                ],
                vec![
                    assigned("religion/norse", "Norse", AssignmentSource::Rule),
                    assigned("poetry", "Poetry", AssignmentSource::Manual),
                ],
            )
        );
    }
}
