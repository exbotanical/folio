//! Open Library: the edition by ISBN, its work and authors, and title-and-author search.

use std::time::Duration;

use serde::Deserialize;

use super::http::Endpoint;
use super::{Contributor, Source, SourceError, SourceName, SourceRecord, non_empty, year};
use crate::core::isbn;
use crate::core::model::edition::{ClassificationScheme, Identifier, IdentifierScheme, Series};
use crate::core::model::role::Role;
use crate::core::model::work::WorkTitle;

/// Open Library's published limits: 1 request per second without a contact in the User-Agent,
/// and 3 per second with one.
const INTERVAL: Duration = Duration::from_millis(1000);
const IDENTIFIED_INTERVAL: Duration = Duration::from_millis(334);
const SEARCH_FIELDS: &str =
    "key,title,subtitle,author_name,first_publish_year,publisher,language,cover_i";
const SEARCH_LIMIT: &str = "5";
const LC_NAMES: &str = "http://id.loc.gov/authorities/names/";

#[derive(Debug)]
pub struct OpenLibrary {
    endpoint: Endpoint,
    covers: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct EditionJson {
    key: String,
    title: Option<String>,
    subtitle: Option<String>,
    authors: Vec<KeyJson>,
    works: Vec<KeyJson>,
    contributors: Vec<ContributorJson>,
    by_statement: Option<String>,
    languages: Vec<KeyJson>,
    publishers: Vec<String>,
    publish_places: Vec<String>,
    publish_date: Option<String>,
    edition_name: Option<String>,
    number_of_pages: Option<u32>,
    series: Vec<String>,
    isbn_13: Vec<String>,
    isbn_10: Vec<String>,
    lccn: Vec<String>,
    oclc_numbers: Vec<String>,
    lc_classifications: Vec<String>,
    dewey_decimal_class: Vec<String>,
    covers: Vec<i64>,
    /// The title of the original-language work of a translation.
    translation_of: Option<String>,
    translated_from: Vec<KeyJson>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct WorkJson {
    title: Option<String>,
    first_publish_date: Option<String>,
    authors: Vec<WorkAuthorJson>,
    translated_titles: Vec<TranslatedTitleJson>,
    original_languages: Vec<KeyJson>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct TranslatedTitleJson {
    text: Option<String>,
    language: Option<KeyJson>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct WorkAuthorJson {
    author: KeyJson,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct AuthorJson {
    name: Option<String>,
    remote_ids: RemoteIdsJson,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RemoteIdsJson {
    lc_naf: Option<String>,
    wikidata: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct KeyJson {
    key: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct ContributorJson {
    role: Option<String>,
    name: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct SearchJson {
    docs: Vec<SearchDocJson>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct SearchDocJson {
    key: String,
    title: Option<String>,
    subtitle: Option<String>,
    author_name: Vec<String>,
    first_publish_year: Option<i32>,
    cover_i: Option<i64>,
}

impl OpenLibrary {
    /// A client of the API at `base` and the covers at `covers`; `identified` is whether the
    /// User-Agent carries a contact, which raises the request rate.
    #[must_use]
    pub fn new(client: reqwest::Client, base: &str, covers: &str, identified: bool) -> Self {
        let interval = if identified {
            IDENTIFIED_INTERVAL
        } else {
            INTERVAL
        };
        Self {
            endpoint: Endpoint::new(client, base, interval),
            covers: covers.trim_end_matches('/').to_owned(),
        }
    }

    async fn work(&self, edition: &EditionJson) -> Result<Option<WorkJson>, SourceError> {
        match edition.works.first() {
            Some(work) => self.endpoint.json(&format!("{}.json", work.key), &[]).await,
            None => Ok(None),
        }
    }

    async fn authors(&self, keys: &[&str]) -> Result<Vec<Contributor>, SourceError> {
        let mut authors = Vec::new();
        for key in keys {
            let author: Option<AuthorJson> =
                self.endpoint.json(&format!("{key}.json"), &[]).await?;
            if let Some(author) = author
                && let Some(name) = author.name.as_deref().and_then(non_empty)
            {
                authors.push(Contributor {
                    lc_uri: author.remote_ids.lc_naf.map(|id| format!("{LC_NAMES}{id}")),
                    wikidata_id: author.remote_ids.wikidata,
                    ..Contributor::new(&name, Some(Role::Author))
                });
            }
        }
        Ok(authors)
    }

    fn record(
        &self,
        edition: &EditionJson,
        work: Option<WorkJson>,
        authors: Vec<Contributor>,
    ) -> SourceRecord {
        let mut record = SourceRecord::new(SourceName::OpenLibrary);
        let classifications: Vec<_> = edition
            .lc_classifications
            .iter()
            .map(|value| (ClassificationScheme::Lcc, value))
            .chain(
                edition
                    .dewey_decimal_class
                    .iter()
                    .map(|value| (ClassificationScheme::Ddc, value)),
            )
            .filter_map(|(scheme, value)| {
                non_empty(value).map(|value| record.classification(scheme, &value))
            })
            .collect();
        let work = work.unwrap_or_default();
        record.work = super::WorkRecord {
            original_title: edition.translation_of.as_deref().and_then(non_empty),
            title: work.title.as_deref().and_then(non_empty),
            titles: work
                .translated_titles
                .iter()
                .filter_map(|translated| {
                    Some(WorkTitle {
                        title: non_empty(translated.text.as_deref()?)?,
                        language: translated
                            .language
                            .as_ref()
                            .map(|language| key_id(&language.key)),
                    })
                })
                .collect(),
            original_language: work
                .original_languages
                .first()
                .or(edition.translated_from.first())
                .map(|language| key_id(&language.key)),
            first_published: work.first_publish_date.as_deref().and_then(non_empty),
            creators: authors,
            openlibrary_id: edition.works.first().map(|work| key_id(&work.key)),
            ..super::WorkRecord::default()
        };
        record.edition = super::EditionRecord {
            title: edition.title.as_deref().and_then(non_empty),
            subtitle: edition.subtitle.as_deref().and_then(non_empty),
            language: edition
                .languages
                .first()
                .map(|language| key_id(&language.key)),
            publisher: edition.publishers.first().and_then(|text| non_empty(text)),
            place: edition
                .publish_places
                .first()
                .and_then(|text| non_empty(text)),
            year: edition.publish_date.as_deref().and_then(year),
            edition_statement: edition.edition_name.as_deref().and_then(non_empty),
            pages: edition.number_of_pages.filter(|pages| *pages > 0),
            series: edition.series.first().and_then(|text| series(text)),
            contributors: contributors(edition),
            identifiers: identifiers(edition),
            classifications,
            cover_url: edition
                .covers
                .iter()
                .find(|id| **id > 0)
                .map(|id| format!("{}/b/id/{id}-L.jpg", self.covers)),
        };
        record
    }
}

impl Source for OpenLibrary {
    async fn lookup_isbn(&self, isbn: &str) -> Result<Vec<SourceRecord>, SourceError> {
        let Ok(isbn) = isbn::normalize(isbn) else {
            return Ok(Vec::new());
        };
        let edition: Option<EditionJson> = self
            .endpoint
            .json(&format!("/isbn/{isbn}.json"), &[])
            .await?;
        let Some(edition) = edition else {
            return Ok(Vec::new());
        };
        let work = self.work(&edition).await?;
        let mut keys: Vec<&str> = edition
            .authors
            .iter()
            .map(|author| author.key.as_str())
            .collect();
        if keys.is_empty() {
            keys = work
                .iter()
                .flat_map(|work| &work.authors)
                .map(|author| author.author.key.as_str())
                .collect();
        }
        let keys: Vec<String> = keys
            .into_iter()
            .filter(|key| !key.is_empty())
            .map(str::to_owned)
            .collect();
        let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
        let authors = self.authors(&keys).await?;
        Ok(vec![self.record(&edition, work, authors)])
    }

    async fn search(
        &self,
        title: &str,
        author: Option<&str>,
    ) -> Result<Vec<SourceRecord>, SourceError> {
        let mut query = vec![
            ("title", title),
            ("fields", SEARCH_FIELDS),
            ("limit", SEARCH_LIMIT),
        ];
        if let Some(author) = author {
            query.push(("author", author));
        }
        let found: Option<SearchJson> = self.endpoint.json("/search.json", &query).await?;
        Ok(found
            .unwrap_or_default()
            .docs
            .into_iter()
            .map(|doc| {
                let mut record = SourceRecord::new(SourceName::OpenLibrary);
                record.work = super::WorkRecord {
                    title: doc.title.as_deref().and_then(non_empty),
                    first_published: doc.first_publish_year.map(|year| year.to_string()),
                    creators: doc
                        .author_name
                        .iter()
                        .filter_map(|name| non_empty(name))
                        .map(|name| Contributor::new(&name, Some(Role::Author)))
                        .collect(),
                    openlibrary_id: Some(key_id(&doc.key)).filter(|id| !id.is_empty()),
                    ..super::WorkRecord::default()
                };
                record.edition.subtitle = doc.subtitle.as_deref().and_then(non_empty);
                record.edition.cover_url = doc
                    .cover_i
                    .filter(|id| *id > 0)
                    .map(|id| format!("{}/b/id/{id}-L.jpg", self.covers));
                record
            })
            .collect())
    }
}

/// The last segment of a key such as `/works/OL3392002W`.
fn key_id(key: &str) -> String {
    key.rsplit('/').next().unwrap_or_default().to_owned()
}

/// Parses `Oxford paperbacks ; 12` into the series title and number.
fn series(text: &str) -> Option<Series> {
    let (title, number) = match text.split_once(';') {
        Some((title, number)) => (title, non_empty(number)),
        None => (text, None),
    };
    Some(Series {
        title: non_empty(title)?,
        number,
    })
}

/// The structured contributors with their roles, plus the translators that `by_statement`
/// names when no structured contributor is a translator.
fn contributors(edition: &EditionJson) -> Vec<Contributor> {
    let mut contributors: Vec<Contributor> = edition
        .contributors
        .iter()
        .filter_map(|contributor| {
            let name = non_empty(contributor.name.as_deref()?)?;
            let role = contributor.role.as_deref().and_then(Role::from_label);
            Some(Contributor::new(&name, role))
        })
        .collect();
    if !contributors
        .iter()
        .any(|contributor| contributor.role == Some(Role::Translator))
    {
        let statement = edition.by_statement.as_deref().unwrap_or_default();
        contributors.extend(
            translators(statement)
                .iter()
                .map(|name| Contributor::new(name, Some(Role::Translator))),
        );
    }
    contributors
}

/// The names that a statement of responsibility credits with a translation: the names after the
/// first ` by ` that follows `transl` in a clause, up to a comma, ` with `, or a bracket, split
/// at ` and ` and ` & `.
fn translators(statement: &str) -> Vec<String> {
    statement
        .split(';')
        .filter_map(|clause| {
            let lower = clause.to_ascii_lowercase();
            let translation = lower.find("transl")?;
            let by = lower[translation..].find(" by ")? + translation + " by ".len();
            let names = &clause[by..];
            let end = [",", " with ", "[", "("]
                .iter()
                .filter_map(|stop| names.find(stop))
                .min()
                .unwrap_or(names.len());
            Some(names[..end].to_owned())
        })
        .flat_map(|names| {
            names
                .split(" and ")
                .flat_map(|name| name.split(" & "))
                .filter_map(super::clean_name)
                .collect::<Vec<_>>()
        })
        .collect()
}

fn identifiers(edition: &EditionJson) -> Vec<Identifier> {
    let identifier = |scheme, value: &str| Identifier {
        scheme,
        value: value.trim().to_owned(),
    };
    let isbns = edition
        .isbn_13
        .iter()
        .chain(&edition.isbn_10)
        .filter_map(|value| isbn::normalize(value).ok())
        .map(|value| identifier(IdentifierScheme::Isbn13, &value));
    let others = [
        (IdentifierScheme::Lccn, &edition.lccn),
        (IdentifierScheme::Oclc, &edition.oclc_numbers),
    ]
    .into_iter()
    .flat_map(|(scheme, values)| values.iter().map(move |value| identifier(scheme, value)));
    let olid = Some(key_id(&edition.key))
        .filter(|id| !id.is_empty())
        .map(|id| identifier(IdentifierScheme::Olid, &id));
    isbns
        .chain(others)
        .chain(olid)
        .fold(Vec::new(), |mut unique, identifier| {
            if !identifier.value.is_empty() && !unique.contains(&identifier) {
                unique.push(identifier);
            }
            unique
        })
}

#[cfg(test)]
mod tests {
    use wiremock::matchers::{method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::core::model::edition::Classification;
    use crate::sources::http::client;
    use crate::sources::testing::fixture;

    async fn server() -> MockServer {
        let server = MockServer::start().await;
        let routes = [
            (
                "/books/OL1881063M.json",
                "openlibrary-edition-OL1881063M.json",
            ),
            ("/works/OL3392002W.json", "openlibrary-work-OL3392002W.json"),
            (
                "/authors/OL555045A.json",
                "openlibrary-author-OL555045A.json",
            ),
        ];
        for (route, file) in routes {
            Mock::given(method("GET"))
                .and(path(route))
                .respond_with(ResponseTemplate::new(200).set_body_string(fixture(file)))
                .mount(&server)
                .await;
        }
        Mock::given(path("/isbn/9780195066340.json"))
            .respond_with(
                ResponseTemplate::new(302).insert_header("location", "/books/OL1881063M.json"),
            )
            .mount(&server)
            .await;
        Mock::given(path("/search.json"))
            .and(query_param("title", "the decline of the west"))
            .and(query_param("author", "spengler"))
            .and(query_param("fields", SEARCH_FIELDS))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_string(fixture("openlibrary-search-decline-of-the-west.json")),
            )
            .mount(&server)
            .await;
        Mock::given(path("/search.json"))
            .and(query_param("title", "the poetic edda"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_string(fixture("openlibrary-search-poetic-edda.json")),
            )
            .mount(&server)
            .await;
        server
    }

    fn source(server: &MockServer) -> OpenLibrary {
        OpenLibrary::new(
            client(None).unwrap(),
            &server.uri(),
            "https://covers.test",
            true,
        )
    }

    #[tokio::test]
    async fn lookup_isbn_follows_the_redirect_and_reads_the_edition_work_and_author() {
        let server = server().await;
        let records = source(&server).lookup_isbn("9780195066340").await.unwrap();
        let classification = |scheme, value: &str| Classification {
            scheme,
            value: value.into(),
            source: Some("openlibrary".into()),
        };
        let identifier = |scheme, value: &str| Identifier {
            scheme,
            value: value.into(),
        };
        let expected = SourceRecord {
            source: SourceName::OpenLibrary,
            work: super::super::WorkRecord {
                title: Some("Der Untergang des Abendlandes".into()),
                first_published: Some("1920".into()),
                creators: vec![Contributor {
                    lc_uri: Some("http://id.loc.gov/authorities/names/n50021162".into()),
                    wikidata_id: Some("Q57112".into()),
                    ..Contributor::new("Oswald Spengler", Some(Role::Author))
                }],
                openlibrary_id: Some("OL3392002W".into()),
                ..super::super::WorkRecord::default()
            },
            edition: super::super::EditionRecord {
                title: Some("The Decline of the West".into()),
                subtitle: None,
                language: Some("eng".into()),
                publisher: Some("Oxford University Press".into()),
                place: Some("New York, USA".into()),
                year: Some(1991),
                edition_statement: Some("An Abridged Edition".into()),
                pages: Some(486),
                series: Some(Series {
                    title: "Oxford Paperbacks".into(),
                    number: None,
                }),
                contributors: vec![
                    Contributor::new("H. Stuart Hughes", Some(Role::WriterOfIntroduction)),
                    Contributor::new("Helmut Werner", Some(Role::Editor)),
                    Contributor::new("Charles Francis Atkinson", Some(Role::Translator)),
                ],
                identifiers: vec![
                    identifier(IdentifierScheme::Isbn13, "9780195066340"),
                    identifier(IdentifierScheme::Isbn13, "9780195067514"),
                    identifier(IdentifierScheme::Lccn, "90041662"),
                    identifier(IdentifierScheme::Oclc, "21975268"),
                    identifier(IdentifierScheme::Olid, "OL1881063M"),
                ],
                classifications: vec![
                    classification(ClassificationScheme::Lcc, "CB83 .S63 1991"),
                    classification(ClassificationScheme::Lcc, "CB83.S63 1991"),
                    classification(ClassificationScheme::Ddc, "909"),
                ],
                cover_url: Some("https://covers.test/b/id/121686-L.jpg".into()),
            },
        };
        assert_eq!(records, [expected]);
    }

    #[tokio::test]
    async fn an_unknown_or_invalid_isbn_has_no_records() {
        let server = server().await;
        let source = source(&server);
        for isbn in ["9780000000002", "../works/OL3392002W"] {
            assert_eq!(source.lookup_isbn(isbn).await.unwrap(), [], "{isbn}");
        }
    }

    #[tokio::test]
    async fn search_returns_work_records() {
        let server = server().await;
        let source = source(&server);
        let decline = source
            .search("the decline of the west", Some("spengler"))
            .await
            .unwrap();
        let edda = source.search("the poetic edda", None).await.unwrap();
        let summary =
            |records: &[SourceRecord]| -> Vec<(Option<String>, Vec<String>, Option<String>)> {
                records
                    .iter()
                    .map(|record| {
                        (
                            record.work.title.clone(),
                            record
                                .work
                                .creators
                                .iter()
                                .map(|creator| creator.name.clone())
                                .collect(),
                            record.work.openlibrary_id.clone(),
                        )
                    })
                    .collect()
            };
        assert_eq!(
            (
                decline.len(),
                summary(&decline[..1]),
                decline[0].work.first_published.as_deref()
            ),
            (
                5,
                vec![(
                    Some("Der Untergang des Abendlandes".into()),
                    vec!["Oswald Spengler".into()],
                    Some("OL3392002W".into())
                )],
                Some("1918")
            )
        );
        assert_eq!(
            (
                edda.len(),
                summary(&edda[..1]),
                edda[0].edition.cover_url.as_deref()
            ),
            (
                5,
                vec![(
                    Some("The Poetic Edda".into()),
                    vec!["Henry Adams Bellows".into()],
                    Some("OL18268628W".into())
                )],
                Some("https://covers.test/b/id/12723256-L.jpg")
            )
        );
    }

    #[test]
    fn translators_are_read_from_statements_of_responsibility() {
        let cases: [(&str, &[&str]); 6] = [
            (
                "by Oswald Spengler ; authorized translation with notes by Charles Francis Atkinson",
                &["Charles Francis Atkinson"],
            ),
            (
                "Snorri Sturluson ; translated with an introduction and notes by Jesse L. Byock.",
                &["Jesse L. Byock"],
            ),
            (
                "translated from the German by A. Smith and B. Jones, with an introduction by C. Brown",
                &["A. Smith", "B. Jones"],
            ),
            (
                "edited by Helmut Werner [and] translated by X & Y",
                &["X", "Y"],
            ),
            ("Oswald Spengler ; an abridged ed. by Helmut Werner", &[]),
            ("", &[]),
        ];
        for (statement, expected) in cases {
            assert_eq!(translators(statement), expected, "{statement}");
        }
    }

    #[test]
    fn by_statement_translators_apply_only_without_a_structured_translator() {
        let statement = Some("translated by Jesse L. Byock".to_owned());
        let structured = EditionJson {
            contributors: vec![ContributorJson {
                role: Some("Translator".into()),
                name: Some("Someone Else".into()),
            }],
            by_statement: statement.clone(),
            ..EditionJson::default()
        };
        let unstructured = EditionJson {
            contributors: vec![ContributorJson {
                role: Some("Cover design".into()),
                name: Some("Designer".into()),
            }],
            by_statement: statement,
            ..EditionJson::default()
        };
        assert_eq!(
            (contributors(&structured), contributors(&unstructured)),
            (
                vec![Contributor::new("Someone Else", Some(Role::Translator))],
                vec![
                    Contributor::new("Designer", None),
                    Contributor::new("Jesse L. Byock", Some(Role::Translator)),
                ]
            )
        );
    }

    #[test]
    fn translations_carry_their_original_title_language_and_translated_titles() {
        let source = OpenLibrary::new(
            client(None).unwrap(),
            "https://openlibrary.test",
            "https://covers.test",
            false,
        );
        let key = |key: &str| KeyJson { key: key.into() };
        let edition = EditionJson {
            translation_of: Some("Der Untergang des Abendlandes".into()),
            translated_from: vec![key("/languages/ger")],
            ..EditionJson::default()
        };
        let work = WorkJson {
            translated_titles: vec![
                TranslatedTitleJson {
                    text: Some("The Decline of the West".into()),
                    language: Some(key("/languages/eng")),
                },
                TranslatedTitleJson {
                    text: Some(" ".into()),
                    language: None,
                },
            ],
            original_languages: vec![key("/languages/ger")],
            ..WorkJson::default()
        };
        let cases = [(Some(work), Some("ger")), (None, Some("ger"))];
        for (work, language) in cases {
            let translated = work.is_some();
            let record = source.record(&edition, work, Vec::new());
            assert_eq!(
                (
                    record.work.original_title.as_deref(),
                    record.work.original_language.as_deref(),
                    record.work.titles.len(),
                ),
                (
                    Some("Der Untergang des Abendlandes"),
                    language,
                    usize::from(translated)
                )
            );
        }
    }

    #[test]
    fn series_statements_split_at_the_semicolon() {
        let series_of = |title: &str, number: Option<&str>| {
            Some(Series {
                title: title.into(),
                number: number.map(Into::into),
            })
        };
        let cases = [
            ("Oxford Paperbacks", series_of("Oxford Paperbacks", None)),
            (
                "Penguin classics ; L123",
                series_of("Penguin classics", Some("L123")),
            ),
            (" ; 3", None),
        ];
        for (text, expected) in cases {
            assert_eq!(series(text), expected, "{text}");
        }
    }

    #[tokio::test]
    async fn a_malformed_edition_is_a_typed_error() {
        let server = MockServer::start().await;
        Mock::given(path("/isbn/9780195066340.json"))
            .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"title": 5}"#))
            .mount(&server)
            .await;
        assert!(matches!(
            source(&server).lookup_isbn("9780195066340").await,
            Err(SourceError::Json { .. })
        ));
    }
}
