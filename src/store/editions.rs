use std::collections::HashMap;

use sqlx::types::Json;
use sqlx::{Connection, Executor, FromRow, Sqlite, SqliteConnection, SqlitePool};

use super::search::ListFilter;
use super::{ContributionRow, Error, Page, Transaction, integer, search};
use crate::core::fields::{FieldDefinitions, FieldOwner, FieldValues};
use crate::core::model::edition::{
    Classification, ClassificationScheme, Edition, EditionId, Identifier, IdentifierScheme, Part,
    PartId,
};
use crate::core::model::subject::AssignmentSource;
use crate::core::model::work::WorkId;

const ENTITY: &str = "edition";

#[derive(FromRow)]
struct EditionRow {
    work_id: WorkId,
    title_proper: String,
    subtitle: Option<String>,
    non_filing: u32,
    language: Option<String>,
    translated_from: Option<String>,
    is_translation: bool,
    translation_source: AssignmentSource,
    publisher: Option<String>,
    place: Option<String>,
    year: Option<i32>,
    edition_statement: Option<String>,
    pages: Option<u32>,
    series_title: Option<String>,
    series_number: Option<String>,
    notes: Option<String>,
    cover_url: Option<String>,
    fields: Json<FieldValues>,
}

#[derive(FromRow)]
struct IdentifierRow {
    scheme: IdentifierScheme,
    value: String,
}

#[derive(FromRow)]
struct ClassificationRow {
    scheme: ClassificationScheme,
    value: String,
    source: Option<String>,
}

impl From<ClassificationRow> for Classification {
    fn from(row: ClassificationRow) -> Self {
        Self {
            scheme: row.scheme,
            value: row.value,
            source: row.source,
        }
    }
}

#[derive(FromRow)]
struct PartRow {
    id: PartId,
    edition_id: EditionId,
    designation: String,
    title: Option<String>,
}

/// # Errors
///
/// Returns [`Error::Fields`] when a user field value is invalid, [`Error::BrokenReference`] when
/// the work or a contributor does not exist, [`Error::Conflict`] when an identifier repeats, and
/// [`Error::Database`] when a query fails.
pub async fn create(
    conn: &mut SqliteConnection,
    definitions: &FieldDefinitions,
    edition: &Edition,
) -> Result<EditionId, Error> {
    definitions.validate(FieldOwner::Edition, &edition.fields)?;
    let mut tx = conn.begin().await?;
    let id = sqlx::query_scalar(
        "INSERT INTO editions (work_id, title_proper, subtitle, non_filing, language, \
         translated_from, is_translation, translation_source, publisher, place, year, \
         edition_statement, pages, series_title, series_number, notes, cover_url, fields) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
    )
    .bind(edition.work)
    .bind(&edition.title_proper)
    .bind(&edition.subtitle)
    .bind(edition.non_filing)
    .bind(&edition.language)
    .bind(&edition.translated_from)
    .bind(edition.is_translation)
    .bind(edition.translation_source)
    .bind(&edition.publisher)
    .bind(&edition.place)
    .bind(edition.year)
    .bind(&edition.edition_statement)
    .bind(edition.pages)
    .bind(&edition.series_title)
    .bind(&edition.series_number)
    .bind(&edition.notes)
    .bind(&edition.cover_url)
    .bind(Json(&edition.fields))
    .fetch_one(&mut *tx)
    .await
    .map_err(Error::constraint("work"))?;
    insert_children(&mut tx, id, edition).await?;
    tx.commit().await?;
    Ok(id)
}

/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn get(conn: &mut SqliteConnection, id: EditionId) -> Result<Option<Edition>, Error> {
    let Some(row) = sqlx::query_as::<_, EditionRow>(
        "SELECT work_id, title_proper, subtitle, non_filing, language, translated_from, \
         is_translation, translation_source, publisher, place, year, edition_statement, pages, \
         series_title, series_number, notes, cover_url, fields FROM editions WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?
    else {
        return Ok(None);
    };
    let identifiers = sqlx::query_as::<_, IdentifierRow>(
        "SELECT scheme, value FROM edition_identifiers WHERE edition_id = ? ORDER BY rowid",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let contributions = sqlx::query_as::<_, ContributionRow>(
        "SELECT agent_id, role FROM edition_contributions WHERE edition_id = ? ORDER BY position",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let classifications = sqlx::query_as::<_, ClassificationRow>(
        "SELECT scheme, value, source FROM edition_classifications WHERE edition_id = ? \
         ORDER BY position",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    Ok(Some(Edition {
        work: row.work_id,
        title_proper: row.title_proper,
        subtitle: row.subtitle,
        non_filing: row.non_filing,
        language: row.language,
        translated_from: row.translated_from,
        is_translation: row.is_translation,
        translation_source: row.translation_source,
        publisher: row.publisher,
        place: row.place,
        year: row.year,
        edition_statement: row.edition_statement,
        pages: row.pages,
        series_title: row.series_title,
        series_number: row.series_number,
        notes: row.notes,
        cover_url: row.cover_url,
        fields: row.fields.0,
        identifiers: identifiers
            .into_iter()
            .map(|row| Identifier {
                scheme: row.scheme,
                value: row.value,
            })
            .collect(),
        contributions: contributions.into_iter().map(Into::into).collect(),
        classifications: classifications.into_iter().map(Into::into).collect(),
    }))
}

/// The first edition that has one of the identifiers, with its work. An ISSN identifies a
/// serial rather than one of its issues, so it is left out of the comparison.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn find_by_identifier<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    identifiers: &[Identifier],
) -> Result<Option<(EditionId, WorkId)>, Error> {
    Ok(sqlx::query_as(
        "SELECT editions.id, editions.work_id FROM edition_identifiers \
         JOIN editions ON editions.id = edition_identifiers.edition_id \
         WHERE scheme <> 'issn' AND (scheme, value) IN \
         (SELECT value ->> '$.scheme', value ->> '$.value' FROM json_each(?)) \
         ORDER BY editions.id LIMIT 1",
    )
    .bind(Json(identifiers))
    .fetch_optional(db)
    .await?)
}

/// The editions in order of title without its non-filing characters, `limit` of them from
/// `offset`. With a query, only the editions of the works that it matches as
/// [`works::list`](super::works::list) does.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn list(
    pool: &SqlitePool,
    query: Option<&str>,
    offset: u32,
    limit: u32,
) -> Result<Page<(EditionId, Edition)>, Error> {
    let expression = match search::filter(query) {
        ListFilter::Every => None,
        ListFilter::Matching(expression) => Some(expression),
        ListFilter::Nothing => return Ok(Page::empty()),
    };
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM editions WHERE ?1 IS NULL \
         OR work_id IN (SELECT rowid FROM work_search WHERE work_search MATCH ?1)",
    )
    .bind(&expression)
    .fetch_one(pool)
    .await?;
    let ids: Vec<EditionId> = sqlx::query_scalar(
        "SELECT id FROM editions WHERE ?1 IS NULL \
         OR work_id IN (SELECT rowid FROM work_search WHERE work_search MATCH ?1) \
         ORDER BY substr(title_proper, non_filing + 1) COLLATE NOCASE, id LIMIT ?2 OFFSET ?3",
    )
    .bind(&expression)
    .bind(integer(limit))
    .bind(integer(offset))
    .fetch_all(pool)
    .await?;
    let mut conn = pool.acquire().await?;
    let mut entries = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(edition) = get(&mut conn, id).await? {
            entries.push((id, edition));
        }
    }
    Ok(Page {
        total: u32::try_from(total).unwrap_or(u32::MAX),
        entries,
    })
}

/// The editions of the work in the order they were stored.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn of_work(
    conn: &mut SqliteConnection,
    work: WorkId,
) -> Result<Vec<(EditionId, Edition)>, Error> {
    let ids: Vec<EditionId> =
        sqlx::query_scalar("SELECT id FROM editions WHERE work_id = ? ORDER BY id")
            .bind(work)
            .fetch_all(&mut *conn)
            .await?;
    let mut entries = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(edition) = get(conn, id).await? {
            entries.push((id, edition));
        }
    }
    Ok(entries)
}

/// Replaces the edition's values, identifiers, contributions, and classifications. Its parts
/// are kept, because items refer to them.
///
/// # Errors
///
/// Returns [`Error::NotFound`] when no edition has the id, and the errors of [`create`].
pub async fn update(
    conn: &mut SqliteConnection,
    definitions: &FieldDefinitions,
    id: EditionId,
    edition: &Edition,
) -> Result<(), Error> {
    definitions.validate(FieldOwner::Edition, &edition.fields)?;
    let mut tx = conn.begin().await?;
    let updated = sqlx::query(
        "UPDATE editions SET work_id = ?, title_proper = ?, subtitle = ?, non_filing = ?, \
         language = ?, translated_from = ?, is_translation = ?, translation_source = ?, \
         publisher = ?, place = ?, year = ?, edition_statement = ?, pages = ?, \
         series_title = ?, series_number = ?, notes = ?, cover_url = ?, fields = ? WHERE id = ?",
    )
    .bind(edition.work)
    .bind(&edition.title_proper)
    .bind(&edition.subtitle)
    .bind(edition.non_filing)
    .bind(&edition.language)
    .bind(&edition.translated_from)
    .bind(edition.is_translation)
    .bind(edition.translation_source)
    .bind(&edition.publisher)
    .bind(&edition.place)
    .bind(edition.year)
    .bind(&edition.edition_statement)
    .bind(edition.pages)
    .bind(&edition.series_title)
    .bind(&edition.series_number)
    .bind(&edition.notes)
    .bind(&edition.cover_url)
    .bind(Json(&edition.fields))
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(Error::constraint("work"))?;
    if updated.rows_affected() == 0 {
        return Err(Error::not_found(ENTITY, &id.0));
    }
    for statement in [
        "DELETE FROM edition_identifiers WHERE edition_id = ?",
        "DELETE FROM edition_contributions WHERE edition_id = ?",
        "DELETE FROM edition_classifications WHERE edition_id = ?",
    ] {
        sqlx::query(statement).bind(id).execute(&mut *tx).await?;
    }
    insert_children(&mut tx, id, edition).await?;
    tx.commit().await?;
    Ok(())
}

/// Deletes an edition that no item carries, with its parts.
///
/// # Errors
///
/// Returns [`Error::NotFound`] when no edition has the id, [`Error::BrokenReference`] when an item
/// carries the edition, and [`Error::Database`] when a query fails.
pub async fn delete(conn: &mut SqliteConnection, id: EditionId) -> Result<(), Error> {
    let deleted = sqlx::query("DELETE FROM editions WHERE id = ?")
        .bind(id)
        .execute(&mut *conn)
        .await
        .map_err(Error::constraint(ENTITY))?;
    if deleted.rows_affected() == 0 {
        return Err(Error::not_found(ENTITY, &id.0));
    }
    Ok(())
}

/// Appends a volume or issue to the edition.
///
/// # Errors
///
/// Returns [`Error::BrokenReference`] when the edition does not exist, and [`Error::Database`] when
/// a query fails.
pub async fn add_part<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    edition: EditionId,
    part: &Part,
) -> Result<PartId, Error> {
    sqlx::query_scalar(
        "INSERT INTO edition_parts (edition_id, position, designation, title) \
         SELECT ?1, coalesce(max(position) + 1, 0), ?2, ?3 FROM edition_parts \
         WHERE edition_id = ?1 \
         RETURNING id",
    )
    .bind(edition)
    .bind(&part.designation)
    .bind(&part.title)
    .fetch_one(db)
    .await
    .map_err(Error::constraint(ENTITY))
}

/// The edition's parts in order.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn parts<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    edition: EditionId,
) -> Result<Vec<(PartId, Part)>, Error> {
    Ok(parts_of(db, &[edition])
        .await?
        .remove(&edition)
        .unwrap_or_default())
}

/// The parts of each of the editions in order, under each edition that has any.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn parts_of<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    editions: &[EditionId],
) -> Result<HashMap<EditionId, Vec<(PartId, Part)>>, Error> {
    let rows = sqlx::query_as::<_, PartRow>(
        "SELECT id, edition_id, designation, title FROM edition_parts \
         WHERE edition_id IN (SELECT value FROM json_each(?)) ORDER BY position",
    )
    .bind(Json(editions))
    .fetch_all(db)
    .await?;
    let mut parts: HashMap<EditionId, Vec<(PartId, Part)>> = HashMap::new();
    for row in rows {
        let part = Part {
            designation: row.designation,
            title: row.title,
        };
        parts
            .entry(row.edition_id)
            .or_default()
            .push((row.id, part));
    }
    Ok(parts)
}

/// Deletes a part that no item carries.
///
/// # Errors
///
/// Returns [`Error::NotFound`] when no part has the id, [`Error::BrokenReference`] when an item
/// carries the part, and [`Error::Database`] when a query fails.
pub async fn remove_part(pool: &SqlitePool, part: PartId) -> Result<(), Error> {
    let deleted = sqlx::query("DELETE FROM edition_parts WHERE id = ?")
        .bind(part)
        .execute(pool)
        .await
        .map_err(Error::constraint("part"))?;
    if deleted.rows_affected() == 0 {
        return Err(Error::not_found("part", &part.0));
    }
    Ok(())
}

/// The classifications of every edition of the work, by edition and then in source order.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn classifications_of_work<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    work: WorkId,
) -> Result<Vec<Classification>, Error> {
    let rows = sqlx::query_as::<_, ClassificationRow>(
        "SELECT scheme, value, source FROM edition_classifications \
         JOIN editions ON editions.id = edition_classifications.edition_id \
         WHERE editions.work_id = ? ORDER BY editions.id, edition_classifications.position",
    )
    .bind(work)
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(Into::into).collect())
}

/// The page count of the first edition of the work that has one.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn pages_of_work<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    work: WorkId,
) -> Result<Option<u32>, Error> {
    Ok(sqlx::query_scalar(
        "SELECT pages FROM editions WHERE work_id = ? AND pages IS NOT NULL ORDER BY id LIMIT 1",
    )
    .bind(work)
    .fetch_optional(db)
    .await?)
}

async fn insert_children(
    tx: &mut Transaction<'_>,
    id: EditionId,
    edition: &Edition,
) -> Result<(), Error> {
    for identifier in &edition.identifiers {
        sqlx::query("INSERT INTO edition_identifiers (edition_id, scheme, value) VALUES (?, ?, ?)")
            .bind(id)
            .bind(identifier.scheme)
            .bind(&identifier.value)
            .execute(&mut **tx)
            .await
            .map_err(Error::constraint("identifier"))?;
    }
    for (position, contribution) in edition.contributions.iter().enumerate() {
        sqlx::query(
            "INSERT INTO edition_contributions (edition_id, position, agent_id, role) \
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
    for (position, classification) in edition.classifications.iter().enumerate() {
        sqlx::query(
            "INSERT INTO edition_classifications (edition_id, position, scheme, value, source) \
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(integer(position))
        .bind(classification.scheme)
        .bind(&classification.value)
        .bind(&classification.source)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::core::fields::{AppliesTo, FieldEntry, FieldTypeName};
    use crate::core::model::agent::AgentId;
    use crate::core::model::contribution::Contribution;
    use crate::core::model::role::Role;
    use crate::core::model::work::{Work, WorkType};
    use crate::store::{agents, memory, testing, works};

    fn definitions() -> FieldDefinitions {
        FieldDefinitions::from_entries(vec![FieldEntry {
            name: "printing".into(),
            applies_to: AppliesTo::Edition,
            type_name: FieldTypeName::Integer,
            values: None,
            label: None,
            enabled: true,
        }])
        .unwrap()
    }

    async fn work(pool: &SqlitePool, title: &str) -> WorkId {
        works::create(
            &mut pool.acquire().await.unwrap(),
            &definitions(),
            &Work::new(title, WorkType::Monograph),
        )
        .await
        .unwrap()
    }

    fn classification(scheme: ClassificationScheme, value: &str) -> Classification {
        Classification {
            scheme,
            value: value.into(),
            source: Some("loc".into()),
        }
    }

    #[tokio::test]
    async fn editions_round_trip_through_create_update_and_delete() {
        let pool = memory().await;
        let work = work(&pool, "Untergang des Abendlandes").await;
        let translator = agents::create(
            &mut pool.acquire().await.unwrap(),
            &testing::agent("Atkinson, Charles Francis"),
        )
        .await
        .unwrap();
        let mut edition = Edition {
            subtitle: Some("Form and actuality".into()),
            non_filing: 4,
            language: Some("eng".into()),
            translated_from: Some("ger".into()),
            publisher: Some("A. A. Knopf".into()),
            place: Some("New York".into()),
            year: Some(1926),
            edition_statement: Some("1st ed.".into()),
            series_title: Some("Borzoi books".into()),
            series_number: Some("12".into()),
            notes: Some("2 v.".into()),
            cover_url: Some("https://covers.test/b/id/1-L.jpg".into()),
            fields: json!({"printing": 2}).as_object().unwrap().clone(),
            identifiers: vec![Identifier {
                scheme: IdentifierScheme::Lccn,
                value: "26009486".into(),
            }],
            contributions: vec![Contribution {
                agent: translator,
                role: Role::Translator,
            }],
            classifications: vec![
                classification(ClassificationScheme::Lcc, "CB83 .S63"),
                classification(ClassificationScheme::Lcsh, "Civilization--History"),
            ],
            ..Edition::new(work, "The decline of the West")
        };
        let id = create(&mut pool.acquire().await.unwrap(), &definitions(), &edition)
            .await
            .unwrap();
        assert_eq!(
            get(&mut pool.acquire().await.unwrap(), id)
                .await
                .unwrap()
                .as_ref(),
            Some(&edition)
        );

        edition.subtitle = None;
        edition.identifiers = vec![Identifier {
            scheme: IdentifierScheme::Isbn13,
            value: "9780199675340".into(),
        }];
        edition.contributions.clear();
        edition.classifications.reverse();
        update(
            &mut pool.acquire().await.unwrap(),
            &definitions(),
            id,
            &edition,
        )
        .await
        .unwrap();
        assert_eq!(
            get(&mut pool.acquire().await.unwrap(), id)
                .await
                .unwrap()
                .as_ref(),
            Some(&edition)
        );

        delete(&mut pool.acquire().await.unwrap(), id)
            .await
            .unwrap();
        assert_eq!(
            get(&mut pool.acquire().await.unwrap(), id).await.unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn list_pages_by_filing_title_and_filters_by_the_works_search() {
        let pool = memory().await;
        let iliad = work(&pool, "Iliad").await;
        let aeneid = work(&pool, "Aeneid").await;
        for (work, title, non_filing) in [
            (iliad, "The Iliad", 4),
            (aeneid, "Aeneid", 0),
            (iliad, "A Bestiary", 2),
        ] {
            let edition = Edition {
                non_filing,
                ..Edition::new(work, title)
            };
            create(&mut pool.acquire().await.unwrap(), &definitions(), &edition)
                .await
                .unwrap();
        }
        let titles = |page: Page<(EditionId, Edition)>| {
            let titles: Vec<String> = page
                .entries
                .into_iter()
                .map(|(_, edition)| edition.title_proper)
                .collect();
            (page.total, titles)
        };
        let cases: [testing::ListCase; 4] = [
            (None, 0, 2, (3, &["Aeneid", "A Bestiary"])),
            (None, 2, 2, (3, &["The Iliad"])),
            (Some("aeneid"), 0, 10, (1, &["Aeneid"])),
            (Some("-"), 0, 10, (0, &[])),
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
    async fn parts_are_appended_in_order_and_removed() {
        let pool = memory().await;
        let work = work(&pool, "Untergang des Abendlandes").await;
        let id = create(
            &mut pool.acquire().await.unwrap(),
            &definitions(),
            &Edition::new(work, "The decline of the West"),
        )
        .await
        .unwrap();
        let first = Part {
            designation: "v. 1".into(),
            title: Some("Form and actuality".into()),
        };
        let second = Part {
            designation: "v. 2".into(),
            title: None,
        };
        let first_id = add_part(&pool, id, &first).await.unwrap();
        let second_id = add_part(&pool, id, &second).await.unwrap();
        assert_eq!(
            parts(&pool, id).await.unwrap(),
            [(first_id, first), (second_id, second.clone())]
        );
        remove_part(&pool, first_id).await.unwrap();
        assert_eq!(parts(&pool, id).await.unwrap(), [(second_id, second)]);
        assert!(matches!(
            remove_part(&pool, first_id).await,
            Err(Error::NotFound { .. })
        ));
        assert!(matches!(
            add_part(
                &pool,
                EditionId(99),
                &Part {
                    designation: "v. 1".into(),
                    title: None
                }
            )
            .await,
            Err(Error::BrokenReference { .. })
        ));
    }

    #[tokio::test]
    async fn classifications_of_work_span_its_editions_in_order() {
        let pool = memory().await;
        let karamazov = work(&pool, "Brat'ia Karamazovy").await;
        let other = work(&pool, "Iliad").await;
        let edition = |work, value: &str| Edition {
            classifications: vec![classification(ClassificationScheme::Lcc, value)],
            ..Edition::new(work, "Title")
        };
        for (work, value) in [
            (karamazov, "PG3326 .B7 1992"),
            (other, "PA4025"),
            (karamazov, "PZ3.D742"),
        ] {
            create(
                &mut pool.acquire().await.unwrap(),
                &definitions(),
                &edition(work, value),
            )
            .await
            .unwrap();
        }
        let values: Vec<String> = classifications_of_work(&pool, karamazov)
            .await
            .unwrap()
            .into_iter()
            .map(|classification| classification.value)
            .collect();
        assert_eq!(values, ["PG3326 .B7 1992", "PZ3.D742"]);
    }

    #[tokio::test]
    async fn invalid_writes_are_errors() {
        let pool = memory().await;
        let work = work(&pool, "Iliad").await;
        let edition = Edition::new(work, "The Iliad");
        let repeated_identifier = Edition {
            identifiers: vec![
                Identifier {
                    scheme: IdentifierScheme::Isbn13,
                    value: "9780199675340".into(),
                };
                2
            ],
            ..edition.clone()
        };
        let invalid_fields = Edition {
            fields: json!({"printing": "2nd"}).as_object().unwrap().clone(),
            ..edition.clone()
        };
        let missing_agent = Edition {
            contributions: vec![Contribution {
                agent: AgentId(99),
                role: Role::Editor,
            }],
            ..edition.clone()
        };
        let definitions = definitions();
        assert!(matches!(
            create(
                &mut pool.acquire().await.unwrap(),
                &definitions,
                &Edition::new(WorkId(99), "x")
            )
            .await,
            Err(Error::BrokenReference { .. })
        ));
        assert!(matches!(
            create(
                &mut pool.acquire().await.unwrap(),
                &definitions,
                &repeated_identifier
            )
            .await,
            Err(Error::Conflict { .. })
        ));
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
                EditionId(99),
                &edition
            )
            .await,
            Err(Error::NotFound { .. })
        ));
        assert!(matches!(
            delete(&mut pool.acquire().await.unwrap(), EditionId(99)).await,
            Err(Error::NotFound { .. })
        ));
        let id = create(&mut pool.acquire().await.unwrap(), &definitions, &edition)
            .await
            .unwrap();
        assert!(matches!(
            update(
                &mut pool.acquire().await.unwrap(),
                &definitions,
                id,
                &invalid_fields
            )
            .await,
            Err(Error::Fields(_))
        ));
    }
}
