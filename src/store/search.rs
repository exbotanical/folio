use sqlx::SqlitePool;

use super::{Error, integer, works};
use crate::core::model::work::{Work, WorkId};

/// The works whose titles, edition titles, or contributors' names contain every word of
/// `query` as a word prefix, best match first.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn works(
    pool: &SqlitePool,
    query: &str,
    limit: u32,
) -> Result<Vec<(WorkId, Work)>, Error> {
    let Some(expression) = match_expression(query) else {
        return Ok(Vec::new());
    };
    let ids: Vec<WorkId> = sqlx::query_scalar(
        "SELECT rowid FROM work_search WHERE work_search MATCH ? ORDER BY bm25(work_search), rowid \
         LIMIT ?",
    )
    .bind(expression)
    .bind(integer(limit))
    .fetch_all(pool)
    .await?;
    let mut conn = super::acquire(pool).await?;
    let mut found = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(work) = works::get(&mut conn, id).await? {
            found.push((id, work));
        }
    }
    Ok(found)
}

/// What a list of the catalogue filters by.
pub(super) enum ListFilter {
    /// No query: every entry.
    Every,
    /// The entries of the works that the match expression matches.
    Matching(String),
    /// A query without words: no entry.
    Nothing,
}

pub(super) fn filter(query: Option<&str>) -> ListFilter {
    match query.map(match_expression) {
        None => ListFilter::Every,
        Some(Some(expression)) => ListFilter::Matching(expression),
        Some(None) => ListFilter::Nothing,
    }
}

/// Quotes each word of `query` as an FTS5 prefix phrase, so that no character of the query is
/// read as FTS5 syntax. Words without a letter or digit are dropped.
pub(super) fn match_expression(query: &str) -> Option<String> {
    let phrases = phrases(query);
    (!phrases.is_empty()).then(|| phrases.join(" "))
}

/// The phrases of [`match_expression`], each matched only in the index column `column`.
pub(super) fn column_expression(column: &str, query: &str) -> Option<String> {
    let phrases: Vec<String> = phrases(query)
        .into_iter()
        .map(|phrase| format!("{column} : {phrase}"))
        .collect();
    (!phrases.is_empty()).then(|| phrases.join(" AND "))
}

fn phrases(query: &str) -> Vec<String> {
    query
        .split_whitespace()
        .filter(|word| word.chars().any(char::is_alphanumeric))
        .map(|word| format!("\"{}\"*", word.replace('"', "\"\"")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fields::FieldDefinitions;
    use crate::core::model::agent::Agent;
    use crate::core::model::contribution::Contribution;
    use crate::core::model::edition::Edition;
    use crate::core::model::role::Role;
    use crate::core::model::work::{WorkTitle, WorkType};
    use crate::store::{agents, editions, memory, testing};

    struct Catalogue {
        pool: SqlitePool,
        spengler: WorkId,
        edda: WorkId,
    }

    async fn catalogue() -> Catalogue {
        let pool = memory().await;
        let definitions = FieldDefinitions::default();
        let author = agents::create(
            &mut pool.acquire().await.unwrap(),
            &Agent {
                aliases: vec!["Shpengler, Osvalʹd".into(), "Špengler, Osvald".into()],
                ..testing::agent("Spengler, Oswald, 1880-1936")
            },
        )
        .await
        .unwrap();
        let translator = agents::create(
            &mut pool.acquire().await.unwrap(),
            &testing::agent("Larrington, Carolyne"),
        )
        .await
        .unwrap();
        let spengler = works::create(
            &mut pool.acquire().await.unwrap(),
            &definitions,
            &Work {
                contributions: vec![Contribution {
                    agent: author,
                    role: Role::Author,
                }],
                titles: vec![WorkTitle {
                    title: "Decline of the West".into(),
                    language: Some("eng".into()),
                }],
                ..Work::new("Untergang des Abendlandes", WorkType::Monograph)
            },
        )
        .await
        .unwrap();
        let edda = works::create(
            &mut pool.acquire().await.unwrap(),
            &definitions,
            &Work::new("Edda Sæmundar", WorkType::Monograph),
        )
        .await
        .unwrap();
        editions::create(
            &mut pool.acquire().await.unwrap(),
            &definitions,
            &Edition {
                contributions: vec![Contribution {
                    agent: translator,
                    role: Role::Translator,
                }],
                ..Edition::new(edda, "The Poetic Edda")
            },
        )
        .await
        .unwrap();
        Catalogue {
            pool,
            spengler,
            edda,
        }
    }

    async fn found(catalogue: &Catalogue, query: &str) -> Vec<WorkId> {
        works(&catalogue.pool, query, 10)
            .await
            .unwrap()
            .into_iter()
            .map(|(id, _)| id)
            .collect()
    }

    #[tokio::test]
    async fn search_matches_titles_and_names_across_the_catalogue() {
        let catalogue = catalogue().await;
        let (spengler, edda) = (catalogue.spengler, catalogue.edda);
        let cases: [(&str, &[WorkId]); 11] = [
            ("untergang", &[spengler]),
            ("decline west", &[spengler]),
            ("spengler decline", &[spengler]),
            ("shpengler", &[spengler]),
            ("osval", &[spengler]),
            ("poetic", &[edda]),
            ("sæmundar", &[edda]),
            ("špengler", &[spengler]),
            ("larrington edda", &[edda]),
            ("edda spengler", &[]),
            ("\"-* OR )", &[]),
        ];
        for (query, expected) in cases {
            assert_eq!(found(&catalogue, query).await, expected, "{query}");
        }
    }

    #[tokio::test]
    async fn the_index_follows_changes_to_titles_and_agents() {
        let catalogue = catalogue().await;
        let pool = &catalogue.pool;
        let definitions = FieldDefinitions::default();
        let mut work = works::get(&mut pool.acquire().await.unwrap(), catalogue.spengler)
            .await
            .unwrap()
            .unwrap();
        let author = work.contributions[0].agent;
        work.titles.clear();
        works::update(
            &mut pool.acquire().await.unwrap(),
            &definitions,
            catalogue.spengler,
            &work,
        )
        .await
        .unwrap();
        agents::update(
            &mut pool.acquire().await.unwrap(),
            author,
            &testing::agent("Spengler, O."),
        )
        .await
        .unwrap();
        assert_eq!(found(&catalogue, "decline").await, []);
        assert_eq!(found(&catalogue, "shpengler").await, []);
        assert_eq!(found(&catalogue, "spengler").await, [catalogue.spengler]);

        let edition = editions::create(
            &mut pool.acquire().await.unwrap(),
            &definitions,
            &Edition::new(catalogue.spengler, "Der Untergang"),
        )
        .await
        .unwrap();
        assert_eq!(found(&catalogue, "der").await, [catalogue.spengler]);
        editions::delete(&mut pool.acquire().await.unwrap(), edition)
            .await
            .unwrap();
        assert_eq!(found(&catalogue, "der").await, []);
        works::update(
            &mut pool.acquire().await.unwrap(),
            &definitions,
            catalogue.spengler,
            &Work {
                contributions: vec![],
                ..work
            },
        )
        .await
        .unwrap();
        works::delete(&mut pool.acquire().await.unwrap(), catalogue.spengler)
            .await
            .unwrap();
        assert_eq!(found(&catalogue, "untergang").await, []);
        assert_eq!(found(&catalogue, "   ").await, []);
    }
}
