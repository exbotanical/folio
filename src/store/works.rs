use sqlx::types::Json;
use sqlx::{Connection, Executor, FromRow, Sqlite, SqliteConnection, SqlitePool};
use time::Date;

use super::search::ListFilter;
use super::{ContributionRow, Error, Page, Transaction, integer, search};
use crate::core::fields::{FieldDefinitions, FieldOwner, FieldValues};
use crate::core::model::agent::AgentId;
use crate::core::model::edition::{Classification, Identifier};
use crate::core::model::subject::AssignmentSource;
use crate::core::model::work::{
    Form, Reading, ReadingStatus, RelationKind, Work, WorkId, WorkRelation, WorkTitle, WorkType,
};

const ENTITY: &str = "work";

#[derive(FromRow)]
struct WorkRow {
    preferred_title: String,
    original_title: Option<String>,
    original_language: Option<String>,
    first_published: Option<String>,
    work_type: WorkType,
    form: Option<String>,
    form_source: Option<AssignmentSource>,
    form_evidence: Option<Json<Classification>>,
    notes: Option<String>,
    fields: Json<FieldValues>,
    reading_status: ReadingStatus,
    reading_started: Option<Date>,
    reading_finished: Option<Date>,
}

#[derive(FromRow)]
struct TitleRow {
    title: String,
    language: Option<String>,
}

#[derive(FromRow)]
struct RelationRow {
    kind: RelationKind,
    target_work_id: WorkId,
}

/// # Errors
///
/// Returns [`Error::Fields`] when a user field value is invalid, [`Error::Invalid`] when a work
/// that is not read has a reading date or the finish precedes the start, [`Error::BrokenReference`] when a
/// contributor or related work does not exist, and [`Error::Database`] when a query fails.
pub async fn create(
    conn: &mut SqliteConnection,
    definitions: &FieldDefinitions,
    work: &Work,
) -> Result<WorkId, Error> {
    definitions.validate(FieldOwner::Work, &work.fields)?;
    let mut tx = conn.begin().await?;
    let (form, form_source, form_evidence) = form_columns(work.form.as_ref());
    let id = sqlx::query_scalar(
        "INSERT INTO works (preferred_title, original_title, original_language, first_published, \
         work_type, form, form_source, form_evidence, notes, fields, reading_status, \
         reading_started, reading_finished) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
         RETURNING id",
    )
    .bind(&work.preferred_title)
    .bind(&work.original_title)
    .bind(&work.original_language)
    .bind(&work.first_published)
    .bind(work.work_type)
    .bind(form)
    .bind(form_source)
    .bind(form_evidence)
    .bind(&work.notes)
    .bind(Json(&work.fields))
    .bind(work.reading.status)
    .bind(work.reading.started)
    .bind(work.reading.finished)
    .fetch_one(&mut *tx)
    .await
    .map_err(Error::constraint(ENTITY))?;
    insert_children(&mut tx, id, work).await?;
    tx.commit().await?;
    Ok(id)
}

/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn get(conn: &mut SqliteConnection, id: WorkId) -> Result<Option<Work>, Error> {
    let Some(row) = sqlx::query_as::<_, WorkRow>(
        "SELECT preferred_title, original_title, original_language, first_published, work_type, \
         form, form_source, form_evidence, notes, fields, reading_status, reading_started, \
         reading_finished FROM works WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?
    else {
        return Ok(None);
    };
    let titles = sqlx::query_as::<_, TitleRow>(
        "SELECT title, language FROM work_titles WHERE work_id = ? ORDER BY id",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let contributions = sqlx::query_as::<_, ContributionRow>(
        "SELECT agent_id, role FROM work_contributions WHERE work_id = ? ORDER BY position",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let relations = sqlx::query_as::<_, RelationRow>(
        "SELECT kind, target_work_id FROM work_relations WHERE work_id = ? ORDER BY position",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let form = row.form.zip(row.form_source).map(|(key, source)| Form {
        key,
        source,
        evidence: row.form_evidence.map(|evidence| evidence.0),
    });
    let reading = Reading {
        status: row.reading_status,
        started: row.reading_started,
        finished: row.reading_finished,
    };
    Ok(Some(Work {
        preferred_title: row.preferred_title,
        original_title: row.original_title,
        original_language: row.original_language,
        first_published: row.first_published,
        work_type: row.work_type,
        form,
        notes: row.notes,
        fields: row.fields.0,
        reading,
        titles: titles
            .into_iter()
            .map(|row| WorkTitle {
                title: row.title,
                language: row.language,
            })
            .collect(),
        contributions: contributions.into_iter().map(Into::into).collect(),
        relations: relations
            .into_iter()
            .map(|row| WorkRelation {
                kind: row.kind,
                target: row.target_work_id,
            })
            .collect(),
    }))
}

/// The ids of every work, in order.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn ids<'c>(db: impl Executor<'c, Database = Sqlite>) -> Result<Vec<WorkId>, Error> {
    Ok(sqlx::query_scalar("SELECT id FROM works ORDER BY id")
        .fetch_all(db)
        .await?)
}

/// The works in order of preferred title, `limit` of them from `offset`. With a query, only the
/// works whose titles, edition titles, or contributors' names contain every word of it as a word
/// prefix.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn list(
    pool: &SqlitePool,
    query: Option<&str>,
    offset: u32,
    limit: u32,
) -> Result<Page<(WorkId, Work)>, Error> {
    let expression = match search::filter(query) {
        ListFilter::Every => None,
        ListFilter::Matching(expression) => Some(expression),
        ListFilter::Nothing => return Ok(Page::empty()),
    };
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM works WHERE ?1 IS NULL \
         OR id IN (SELECT rowid FROM work_search WHERE work_search MATCH ?1)",
    )
    .bind(&expression)
    .fetch_one(pool)
    .await?;
    let ids: Vec<WorkId> = sqlx::query_scalar(
        "SELECT id FROM works WHERE ?1 IS NULL \
         OR id IN (SELECT rowid FROM work_search WHERE work_search MATCH ?1) \
         ORDER BY preferred_title COLLATE NOCASE, id LIMIT ?2 OFFSET ?3",
    )
    .bind(&expression)
    .bind(integer(limit))
    .bind(integer(offset))
    .fetch_all(pool)
    .await?;
    let mut conn = pool.acquire().await?;
    let mut entries = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(work) = get(&mut conn, id).await? {
            entries.push((id, work));
        }
    }
    Ok(Page {
        total: u32::try_from(total).unwrap_or(u32::MAX),
        entries,
    })
}

/// Replaces the work's values, titles, contributions, and relations.
///
/// # Errors
///
/// Returns [`Error::NotFound`] when no work has the id, and the errors of [`create`].
pub async fn update(
    conn: &mut SqliteConnection,
    definitions: &FieldDefinitions,
    id: WorkId,
    work: &Work,
) -> Result<(), Error> {
    definitions.validate(FieldOwner::Work, &work.fields)?;
    let mut tx = conn.begin().await?;
    let (form, form_source, form_evidence) = form_columns(work.form.as_ref());
    let updated = sqlx::query(
        "UPDATE works SET preferred_title = ?, original_title = ?, original_language = ?, \
         first_published = ?, work_type = ?, form = ?, form_source = ?, form_evidence = ?, \
         notes = ?, fields = ?, reading_status = ?, reading_started = ?, reading_finished = ? \
         WHERE id = ?",
    )
    .bind(&work.preferred_title)
    .bind(&work.original_title)
    .bind(&work.original_language)
    .bind(&work.first_published)
    .bind(work.work_type)
    .bind(form)
    .bind(form_source)
    .bind(form_evidence)
    .bind(&work.notes)
    .bind(Json(&work.fields))
    .bind(work.reading.status)
    .bind(work.reading.started)
    .bind(work.reading.finished)
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(Error::constraint(ENTITY))?;
    if updated.rows_affected() == 0 {
        return Err(Error::not_found(ENTITY, &id.0));
    }
    for statement in [
        "DELETE FROM work_titles WHERE work_id = ?",
        "DELETE FROM work_contributions WHERE work_id = ?",
        "DELETE FROM work_relations WHERE work_id = ?",
    ] {
        sqlx::query(statement).bind(id).execute(&mut *tx).await?;
    }
    insert_children(&mut tx, id, work).await?;
    tx.commit().await?;
    Ok(())
}

/// Sets the work's form, leaving its other values unchanged.
///
/// # Errors
///
/// Returns [`Error::NotFound`] when no work has the id, and [`Error::Database`] when a query fails.
pub async fn set_form<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    id: WorkId,
    form: Option<&Form>,
) -> Result<(), Error> {
    let (form, form_source, form_evidence) = form_columns(form);
    let updated =
        sqlx::query("UPDATE works SET form = ?, form_source = ?, form_evidence = ? WHERE id = ?")
            .bind(form)
            .bind(form_source)
            .bind(form_evidence)
            .bind(id)
            .execute(db)
            .await?;
    if updated.rows_affected() == 0 {
        return Err(Error::not_found(ENTITY, &id.0));
    }
    Ok(())
}

/// The work of the first edition that has one of the identifiers.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn find_by_identifier<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    identifiers: &[Identifier],
) -> Result<Option<WorkId>, Error> {
    Ok(sqlx::query_scalar(
        "SELECT editions.work_id FROM edition_identifiers \
         JOIN editions ON editions.id = edition_identifiers.edition_id \
         WHERE (scheme, value) IN \
         (SELECT value ->> '$.scheme', value ->> '$.value' FROM json_each(?)) \
         ORDER BY editions.id LIMIT 1",
    )
    .bind(Json(identifiers))
    .fetch_optional(db)
    .await?)
}

/// The first work with the preferred title, compared without ASCII case, whose first author is
/// `creator`, or that has no author when `creator` is `None`.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn find_by_title<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    preferred_title: &str,
    creator: Option<AgentId>,
) -> Result<Option<WorkId>, Error> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM works WHERE preferred_title = ?1 COLLATE NOCASE \
         AND (SELECT agent_id FROM work_contributions \
              WHERE work_id = works.id AND role = 'aut' ORDER BY position LIMIT 1) IS ?2 \
         ORDER BY id LIMIT 1",
    )
    .bind(preferred_title)
    .bind(creator)
    .fetch_optional(db)
    .await?)
}

/// Deletes the work with its editions, their items, files, locations, and loans, and its titles,
/// contributions, relations, subjects, and reading status, in one transaction; other works'
/// relations to it go too. Agents stay, whether or not another work names them. Returns the
/// paths of the deleted items' files relative to the archive root, in order; the files
/// themselves are left alone.
///
/// # Errors
///
/// Returns [`Error::NotFound`] when no work has the id, and [`Error::Database`] when a query fails.
pub async fn delete(conn: &mut SqliteConnection, id: WorkId) -> Result<Vec<String>, Error> {
    let mut tx = conn.begin().await?;
    let paths = sqlx::query_scalar(
        "SELECT item_files.path FROM item_files JOIN items ON items.id = item_files.item_id \
         JOIN editions ON editions.id = items.edition_id WHERE editions.work_id = ? \
         ORDER BY item_files.path",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    for statement in [
        "DELETE FROM work_relations WHERE target_work_id = ?",
        "DELETE FROM items WHERE edition_id IN (SELECT id FROM editions WHERE work_id = ?)",
        "DELETE FROM editions WHERE work_id = ?",
    ] {
        sqlx::query(statement).bind(id).execute(&mut *tx).await?;
    }
    let deleted = sqlx::query("DELETE FROM works WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    if deleted.rows_affected() == 0 {
        return Err(Error::not_found(ENTITY, &id.0));
    }
    tx.commit().await?;
    Ok(paths)
}

fn form_columns(
    form: Option<&Form>,
) -> (
    Option<&str>,
    Option<AssignmentSource>,
    Option<Json<&Classification>>,
) {
    form.map_or((None, None, None), |form| {
        (
            Some(form.key.as_str()),
            Some(form.source),
            form.evidence.as_ref().map(Json),
        )
    })
}

async fn insert_children(tx: &mut Transaction<'_>, id: WorkId, work: &Work) -> Result<(), Error> {
    for title in &work.titles {
        sqlx::query("INSERT INTO work_titles (work_id, title, language) VALUES (?, ?, ?)")
            .bind(id)
            .bind(&title.title)
            .bind(&title.language)
            .execute(&mut **tx)
            .await?;
    }
    for (position, contribution) in work.contributions.iter().enumerate() {
        sqlx::query(
            "INSERT INTO work_contributions (work_id, position, agent_id, role) \
             VALUES (?, ?, ?, ?)",
        )
        .bind(id)
        .bind(integer(position))
        .bind(contribution.agent)
        .bind(contribution.role)
        .execute(&mut **tx)
        .await
        .map_err(Error::constraint("agent"))?;
    }
    for (position, relation) in work.relations.iter().enumerate() {
        sqlx::query(
            "INSERT INTO work_relations (work_id, position, kind, target_work_id) \
             VALUES (?, ?, ?, ?)",
        )
        .bind(id)
        .bind(integer(position))
        .bind(relation.kind)
        .bind(relation.target)
        .execute(&mut **tx)
        .await
        .map_err(Error::constraint(ENTITY))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::core::fields::{AppliesTo, FieldEntry, FieldTypeName};
    use crate::core::model::contribution::Contribution;
    use crate::core::model::role::Role;
    use crate::store::{agents, memory, testing};

    fn definitions() -> FieldDefinitions {
        FieldDefinitions::from_entries(vec![FieldEntry {
            name: "read".into(),
            applies_to: AppliesTo::Work,
            type_name: FieldTypeName::Boolean,
            values: None,
            label: None,
            enabled: true,
        }])
        .unwrap()
    }

    #[tokio::test]
    async fn works_round_trip_through_create_update_and_delete() {
        let pool = memory().await;
        let mut conn = pool.acquire().await.unwrap();
        let author = agents::create(&mut conn, &testing::agent("Spengler, Oswald"))
            .await
            .unwrap();
        let translator = agents::create(&mut conn, &testing::agent("Atkinson, Charles Francis"))
            .await
            .unwrap();
        let mut work = Work {
            original_language: Some("ger".into()),
            first_published: Some("1918-1922".into()),
            form: Some(Form {
                key: "treatise".into(),
                source: AssignmentSource::Manual,
                evidence: None,
            }),
            notes: Some("Two volumes".into()),
            fields: json!({"read": true}).as_object().unwrap().clone(),
            titles: vec![WorkTitle {
                title: "Decline of the West".into(),
                language: Some("eng".into()),
            }],
            contributions: vec![
                Contribution {
                    agent: author,
                    role: Role::Author,
                },
                Contribution {
                    agent: translator,
                    role: Role::AttributedName,
                },
            ],
            ..Work::new("Untergang des Abendlandes", WorkType::Monograph)
        };
        let id = create(&mut conn, &definitions(), &work).await.unwrap();
        assert_eq!(get(&mut conn, id).await.unwrap().as_ref(), Some(&work));

        let abridgement = create(
            &mut conn,
            &definitions(),
            &Work {
                relations: vec![WorkRelation {
                    kind: RelationKind::AdaptationOf,
                    target: id,
                }],
                ..Work::new("Decline of the West (abridged)", WorkType::Monograph)
            },
        )
        .await
        .unwrap();

        work.form = None;
        work.titles.clear();
        work.contributions.truncate(1);
        work.relations = vec![WorkRelation {
            kind: RelationKind::Contains,
            target: abridgement,
        }];
        update(&mut conn, &definitions(), id, &work).await.unwrap();
        assert_eq!(get(&mut conn, id).await.unwrap().as_ref(), Some(&work));
        assert_eq!(ids(&mut *conn).await.unwrap(), [id, abridgement]);

        assert_eq!(
            delete(&mut conn, abridgement).await.unwrap(),
            Vec::<String>::new()
        );
        work.relations.clear();
        assert_eq!(get(&mut conn, id).await.unwrap().as_ref(), Some(&work));
        delete(&mut conn, id).await.unwrap();
        assert_eq!(ids(&mut *conn).await.unwrap(), []);
        assert!(matches!(
            delete(&mut conn, id).await,
            Err(Error::NotFound { .. })
        ));
        assert!(agents::get(&mut conn, author).await.unwrap().is_some());
    }

    #[tokio::test]
    async fn delete_removes_the_editions_items_and_loans_and_returns_the_file_paths() {
        use crate::core::model::edition::Edition;
        use crate::core::model::item::{Item, ItemFile, ItemKind};
        use crate::core::model::loan::Loan;
        use crate::store::{editions, items};

        let pool = memory().await;
        let mut conn = pool.acquire().await.unwrap();
        let definitions = FieldDefinitions::default();
        let id = create(
            &mut conn,
            &definitions,
            &Work::new("Untergang des Abendlandes", WorkType::Monograph),
        )
        .await
        .unwrap();
        let kept = create(
            &mut conn,
            &definitions,
            &Work::new("Edda", WorkType::Monograph),
        )
        .await
        .unwrap();
        let mut stored = Vec::new();
        for (work, name) in [(id, "b.pdf"), (id, "a.epub"), (kept, "edda.pdf")] {
            let edition = editions::create(&mut conn, &definitions, &Edition::new(work, name))
                .await
                .unwrap();
            let item = Item {
                edition,
                part: None,
                kind: ItemKind::File,
                fields: FieldValues::new(),
                notes: None,
            };
            let item = items::create(&mut conn, &definitions, &item).await.unwrap();
            let file = ItemFile {
                path: name.into(),
                format: "pdf".into(),
                byte_size: 4,
                sha256: name.into(),
                partial_md5: Some(name.into()),
                audio: None,
            };
            items::set_file(&mut *conn, &item, &file).await.unwrap();
            stored.push(item);
        }
        drop(conn);
        items::lend(
            &pool,
            &Loan {
                item: stored[0].clone(),
                borrower: "Ada".into(),
                loaned_at: time::macros::date!(2026 - 12 - 01),
                due_at: None,
                returned_at: None,
            },
        )
        .await
        .unwrap();
        let mut conn = pool.acquire().await.unwrap();
        assert_eq!(
            delete(&mut conn, id).await.unwrap(),
            ["a.epub".to_owned(), "b.pdf".to_owned()]
        );
        let remaining: Vec<String> = items::files(&mut *conn)
            .await
            .unwrap()
            .into_iter()
            .map(|(_, file)| file.path)
            .collect();
        assert_eq!(remaining, ["edda.pdf"]);
        assert_eq!(ids(&mut *conn).await.unwrap(), [kept]);
    }

    #[tokio::test]
    async fn list_pages_by_preferred_title_and_filters_by_search() {
        let pool = memory().await;
        for title in ["Iliad", "Aeneid", "Odyssey"] {
            create(
                &mut pool.acquire().await.unwrap(),
                &definitions(),
                &Work::new(title, WorkType::Monograph),
            )
            .await
            .unwrap();
        }
        let titles = |page: Page<(WorkId, Work)>| {
            let titles: Vec<String> = page
                .entries
                .into_iter()
                .map(|(_, work)| work.preferred_title)
                .collect();
            (page.total, titles)
        };
        let cases: [testing::ListCase; 4] = [
            (None, 0, 2, (3, &["Aeneid", "Iliad"])),
            (None, 2, 2, (3, &["Odyssey"])),
            (Some("ody"), 0, 10, (1, &["Odyssey"])),
            (Some("\"*"), 0, 10, (0, &[])),
        ];
        for (query, offset, limit, (total, expected)) in cases {
            assert_eq!(
                titles(list(&pool, query, offset, limit).await.unwrap()),
                (
                    total,
                    expected.iter().map(|title| (*title).to_owned()).collect()
                ),
                "{query:?} {offset}"
            );
        }
    }

    #[tokio::test]
    async fn set_form_replaces_only_the_form() {
        let pool = memory().await;
        let work = Work::new("Edda Sæmundar", WorkType::Monograph);
        let id = create(&mut pool.acquire().await.unwrap(), &definitions(), &work)
            .await
            .unwrap();
        let poetry = Form {
            key: "poetry".into(),
            source: AssignmentSource::Rule,
            evidence: None,
        };
        set_form(&pool, id, Some(&poetry)).await.unwrap();
        assert_eq!(
            get(&mut pool.acquire().await.unwrap(), id)
                .await
                .unwrap()
                .unwrap()
                .form,
            Some(poetry)
        );
        set_form(&pool, id, None).await.unwrap();
        assert_eq!(
            get(&mut pool.acquire().await.unwrap(), id).await.unwrap(),
            Some(work)
        );
    }

    #[tokio::test]
    async fn invalid_writes_are_errors() {
        let pool = memory().await;
        let definitions = definitions();
        let work = Work::new("Iliad", WorkType::Monograph);
        let missing = WorkId(1);
        let invalid_fields = Work {
            fields: json!({"read": "yes"}).as_object().unwrap().clone(),
            ..work.clone()
        };
        let missing_agent = Work {
            contributions: vec![Contribution {
                agent: AgentId(99),
                role: Role::Author,
            }],
            ..work.clone()
        };
        assert!(matches!(
            create(
                &mut pool.acquire().await.unwrap(),
                &definitions,
                &invalid_fields
            )
            .await,
            Err(Error::Fields(_))
        ));
        assert!(matches!(
            create(
                &mut pool.acquire().await.unwrap(),
                &definitions,
                &missing_agent
            )
            .await,
            Err(Error::BrokenReference { .. })
        ));
        assert!(matches!(
            update(
                &mut pool.acquire().await.unwrap(),
                &definitions,
                missing,
                &work
            )
            .await,
            Err(Error::NotFound { .. })
        ));
        assert!(matches!(
            set_form(&pool, missing, None).await,
            Err(Error::NotFound { .. })
        ));
        assert!(matches!(
            delete(&mut pool.acquire().await.unwrap(), missing).await,
            Err(Error::NotFound { .. })
        ));
        assert_eq!(ids(&pool).await.unwrap(), []);
    }
}
