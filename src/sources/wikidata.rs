//! Wikidata over SPARQL: the work item of an Open Library work or an ISBN, with the labels of
//! its genres (P136) and main subjects (P921).

use std::fmt::Write as _;
use std::time::Duration;

use serde::Deserialize;

use super::http::Endpoint;
use super::{SourceError, SourceName, SourceRecord};
use crate::core::isbn;
use crate::core::model::edition::ClassificationScheme;

/// Requests run one at a time; the query service limits processing time per client.
const INTERVAL: Duration = Duration::ZERO;
const ENTITY_PREFIX: &str = "http://www.wikidata.org/entity/";
const GENRE: &str = "genre";
const MAIN_SUBJECT: &str = "main_subject";

#[derive(Debug)]
pub struct Wikidata {
    endpoint: Endpoint,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct ResultsJson {
    results: BindingsJson,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct BindingsJson {
    bindings: Vec<BindingJson>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct BindingJson {
    work: Option<ValueJson>,
    property: Option<ValueJson>,
    value_label: Option<ValueJson>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct ValueJson {
    value: String,
}

impl Wikidata {
    #[must_use]
    pub fn new(client: reqwest::Client, base: &str) -> Self {
        Self {
            endpoint: Endpoint::new(client, base, INTERVAL),
        }
    }

    /// The work item that carries the Open Library work ID (P648), or that an edition with the
    /// ISBN (P212, P957) is an edition of (P629), as a record with the work's genres and main
    /// subjects; `None` when Wikidata has no such item or neither key is usable.
    ///
    /// # Errors
    ///
    /// Returns [`SourceError`] when the query fails or the response does not decode.
    pub async fn work(
        &self,
        openlibrary_work: Option<&str>,
        isbn13: Option<&str>,
    ) -> Result<Option<SourceRecord>, SourceError> {
        let Some(query) = query(openlibrary_work, isbn13) else {
            return Ok(None);
        };
        let found: Option<ResultsJson> = self
            .endpoint
            .json("", &[("query", &query), ("format", "json")])
            .await?;
        Ok(record(&found.unwrap_or_default().results.bindings))
    }
}

/// The SPARQL query, or `None` when the Open Library ID is not of the form `OL<digits>W` and the
/// ISBN is not valid.
fn query(openlibrary_work: Option<&str>, isbn13: Option<&str>) -> Option<String> {
    let mut patterns = Vec::new();
    if let Some(id) = openlibrary_work.filter(|id| is_openlibrary_work(id)) {
        patterns.push(format!(r#"{{ ?work wdt:P648 "{id}" . }}"#));
    }
    if let Some(isbn13) = isbn13.filter(|isbn| isbn::normalize(isbn).is_ok()) {
        if let Some(hyphenated) = isbn::hyphenate(isbn13) {
            patterns.push(format!(
                r#"{{ ?edition wdt:P212 "{hyphenated}" ; wdt:P629 ?work . }}"#
            ));
        }
        if let Some(hyphenated) = isbn::to_isbn10(isbn13).as_deref().and_then(isbn::hyphenate) {
            patterns.push(format!(
                r#"{{ ?edition wdt:P957 "{hyphenated}" ; wdt:P629 ?work . }}"#
            ));
        }
    }
    if patterns.is_empty() {
        return None;
    }
    let mut query = String::from("SELECT ?work ?property ?valueLabel WHERE {\n  ");
    query.push_str(&patterns.join(" UNION "));
    let _ = write!(
        query,
        r#"
  OPTIONAL {{
    {{ ?work wdt:P136 ?value . BIND("{GENRE}" AS ?property) }}
    UNION
    {{ ?work wdt:P921 ?value . BIND("{MAIN_SUBJECT}" AS ?property) }}
  }}
  SERVICE wikibase:label {{ bd:serviceParam wikibase:language "en" . }}
}}"#
    );
    Some(query)
}

fn is_openlibrary_work(id: &str) -> bool {
    id.strip_prefix("OL")
        .and_then(|rest| rest.strip_suffix('W'))
        .is_some_and(|digits| !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()))
}

/// The record of the first work in the bindings, with the labels of its genres and main subjects
/// as classifications.
fn record(bindings: &[BindingJson]) -> Option<SourceRecord> {
    let work = bindings
        .iter()
        .find_map(|binding| binding.work.as_ref())?
        .value
        .strip_prefix(ENTITY_PREFIX)?
        .to_owned();
    let mut record = SourceRecord::new(SourceName::Wikidata);
    for binding in bindings {
        let same_work = binding
            .work
            .as_ref()
            .is_some_and(|value| value.value.strip_prefix(ENTITY_PREFIX) == Some(work.as_str()));
        let (Some(property), Some(label)) = (&binding.property, &binding.value_label) else {
            continue;
        };
        if !same_work {
            continue;
        }
        let scheme = match property.value.as_str() {
            GENRE => ClassificationScheme::WikidataGenre,
            MAIN_SUBJECT => ClassificationScheme::WikidataSubject,
            _ => continue,
        };
        let classification = record.classification(scheme, &label.value);
        if !record.work.classifications.contains(&classification) {
            record.work.classifications.push(classification);
        }
    }
    record.work.wikidata_id = Some(work);
    Some(record)
}

#[cfg(test)]
mod tests {
    use wiremock::matchers::{method, query_param, query_param_contains};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::core::model::edition::Classification;
    use crate::sources::http::client;
    use crate::sources::testing::fixture;

    #[tokio::test]
    async fn work_returns_the_item_with_its_genres_and_main_subjects() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(query_param_contains("query", r#"wdt:P648 "OL3392002W""#))
            .and(query_param_contains(
                "query",
                r#"wdt:P212 "978-0-19-506634-0""#,
            ))
            .and(query_param_contains("query", r#"wdt:P957 "0-19-506634-0""#))
            .and(query_param("format", "json"))
            .respond_with(
                ResponseTemplate::new(200).set_body_string(fixture("wikidata-work-Q854921.json")),
            )
            .mount(&server)
            .await;
        let wikidata = Wikidata::new(client(None).unwrap(), &server.uri());
        let record = wikidata
            .work(Some("OL3392002W"), Some("9780195066340"))
            .await
            .unwrap()
            .unwrap();
        let classification = |scheme, value: &str| Classification {
            scheme,
            value: value.into(),
            source: Some("wikidata".into()),
        };
        let genre = |value| classification(ClassificationScheme::WikidataGenre, value);
        let mut classifications = record.work.classifications;
        classifications.sort_by_key(|classification| classification.scheme as u8);
        assert_eq!(
            (record.work.wikidata_id.as_deref(), classifications),
            (
                Some("Q854921"),
                vec![
                    genre("essay"),
                    genre("philosophy of history"),
                    genre("non-fiction"),
                    classification(
                        ClassificationScheme::WikidataSubject,
                        "philosophy of history"
                    ),
                ],
            )
        );
    }

    #[tokio::test]
    async fn work_without_a_usable_key_or_item_is_none() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_string(r#"{"head":{"vars":[]},"results":{"bindings":[]}}"#),
            )
            .mount(&server)
            .await;
        let wikidata = Wikidata::new(client(None).unwrap(), &server.uri());
        let cases = [
            (Some("OL3392002W\" . } ?x ?y ?z"), None),
            (None, Some("9780195066341")),
            (None, None),
            (Some("OL3392002W"), None),
        ];
        for (openlibrary, isbn) in cases {
            assert_eq!(
                wikidata.work(openlibrary, isbn).await.unwrap(),
                None,
                "{openlibrary:?} {isbn:?}"
            );
        }
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
    }

    #[test]
    fn a_979_isbn_queries_only_p212() {
        let query = query(None, Some("9791090636071")).unwrap();
        assert_eq!(
            (
                query.contains(r#"P212 "979-10-90636-07-1""#),
                query.contains("P957")
            ),
            (true, false)
        );
    }
}
