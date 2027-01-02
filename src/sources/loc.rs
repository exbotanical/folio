//! The Library of Congress catalogue over SRU, with records in MODS.

use std::fmt::Write as _;
use std::time::Duration;

use super::http::Endpoint;
use super::{
    Contributor, EditionRecord, Source, SourceError, SourceName, SourceRecord, WorkRecord,
    clean_name, non_empty, pages, year,
};
use crate::core::isbn;
use crate::core::model::edition::{ClassificationScheme, Identifier, IdentifierScheme, Series};
use crate::core::model::role::Role;
use crate::core::model::work::WorkTitle;
use crate::core::xml::{self, Element};

/// 30 requests per minute.
const INTERVAL: Duration = Duration::from_secs(2);
const MODS: &str = "http://www.loc.gov/mods/v3";
const MAXIMUM_RECORDS: &str = "5";
const LC_URI_PREFIX: &str = "http://id.loc.gov/";

/// The subject elements whose text forms the subdivisions of an LCSH heading.
const SUBDIVISIONS: [&str; 6] = [
    "topic",
    "geographic",
    "temporal",
    "genre",
    "name",
    "titleInfo",
];

#[derive(Debug)]
pub struct Loc {
    endpoint: Endpoint,
}

impl Loc {
    #[must_use]
    pub fn new(client: reqwest::Client, base: &str) -> Self {
        Self {
            endpoint: Endpoint::new(client, base, INTERVAL),
        }
    }

    async fn search_retrieve(&self, query: &str) -> Result<Vec<SourceRecord>, SourceError> {
        let parameters = [
            ("version", "1.1"),
            ("operation", "searchRetrieve"),
            ("query", query),
            ("maximumRecords", MAXIMUM_RECORDS),
            ("recordSchema", "mods"),
        ];
        let Some(body) = self
            .endpoint
            .text("", &parameters, "application/xml")
            .await?
        else {
            return Ok(Vec::new());
        };
        let root = xml::parse(&body).map_err(|source| SourceError::Xml {
            url: self.endpoint.base().to_owned(),
            source,
        })?;
        Ok(root
            .descendants()
            .into_iter()
            .filter(|element| element.is(MODS, "mods"))
            .map(record)
            .collect())
    }
}

impl Source for Loc {
    async fn lookup_isbn(&self, isbn: &str) -> Result<Vec<SourceRecord>, SourceError> {
        self.search_retrieve(&format!("bath.isbn={}", cql_term(isbn)))
            .await
    }

    async fn search(
        &self,
        title: &str,
        author: Option<&str>,
    ) -> Result<Vec<SourceRecord>, SourceError> {
        let mut query = format!("dc.title=\"{}\"", cql_term(title));
        if let Some(author) = author {
            let _ = write!(query, " and dc.creator=\"{}\"", cql_term(author));
        }
        self.search_retrieve(&query).await
    }
}

/// A search term without the characters that CQL quotes and escapes.
fn cql_term(text: &str) -> String {
    text.chars().filter(|c| !matches!(c, '"' | '\\')).collect()
}

fn record(mods: &Element) -> SourceRecord {
    let mut record = SourceRecord::new(SourceName::Loc);
    let original_language = languages(mods, true).into_iter().next();
    let (creators, contributors) = names(mods);
    let classifications = classifications(mods)
        .into_iter()
        .map(|(scheme, value)| record.classification(scheme, &value))
        .collect();
    let language = languages(mods, false).into_iter().next();
    record.work = WorkRecord {
        original_title: mods
            .elements_named(MODS, "titleInfo")
            .find(|title| title.attribute(None, "type") == Some("uniform"))
            .and_then(|title| title.element(MODS, "title"))
            .and_then(Element::trimmed_text)
            .and_then(|uniform| original_title(&uniform, original_language.is_some())),
        titles: variant_titles(mods, language.as_deref()),
        original_language,
        creators,
        ..WorkRecord::default()
    };
    let origin = mods.element(MODS, "originInfo");
    let title = mods
        .elements_named(MODS, "titleInfo")
        .find(|title| title.attribute(None, "type").is_none());
    let origin_text = |path: &[&str]| origin.and_then(|origin| descendant_text(origin, path));
    record.edition = EditionRecord {
        title: title.and_then(title_proper),
        subtitle: title
            .and_then(|title| title.element(MODS, "subTitle"))
            .and_then(Element::trimmed_text),
        language,
        publisher: origin_text(&["agent", "namePart"]).or_else(|| origin_text(&["publisher"])),
        place: origin.and_then(|origin| {
            origin
                .elements_named(MODS, "place")
                .filter_map(|place| place.element(MODS, "placeTerm"))
                .find(|term| term.attribute(None, "type") == Some("text"))
                .and_then(Element::trimmed_text)
        }),
        year: origin
            .into_iter()
            .flat_map(|origin| origin.elements_named(MODS, "dateIssued"))
            .filter(|date| date.attribute(None, "encoding").is_none())
            .find_map(|date| year(&date.text())),
        edition_statement: origin_text(&["edition"]),
        pages: mods
            .element(MODS, "physicalDescription")
            .and_then(|description| description.element(MODS, "extent"))
            .and_then(Element::trimmed_text)
            .and_then(|extent| pages(&extent)),
        series: series(mods),
        contributors,
        identifiers: identifiers(mods),
        classifications,
        cover_url: None,
    };
    record
}

/// The title proper: the non-filing characters joined to the title, as in `The decline of the
/// West`.
fn title_proper(title: &Element) -> Option<String> {
    let text = |name| title.element(MODS, name).and_then(Element::trimmed_text);
    match (text("nonSort"), text("title")) {
        (Some(article), Some(rest)) => Some(format!("{article} {rest}")),
        (None, rest) => rest,
        (article, None) => article,
    }
}

/// The variant titles of the record: each alternative title, in the edition's language, and each
/// translated title, in the language it names.
fn variant_titles(mods: &Element, language: Option<&str>) -> Vec<WorkTitle> {
    mods.elements_named(MODS, "titleInfo")
        .filter_map(|title| {
            let language = match title.attribute(None, "type") {
                Some("alternative") => language.map(str::to_owned),
                Some("translated") => title.attribute(None, "lang").map(str::to_owned),
                _ => return None,
            };
            Some(WorkTitle {
                title: title_proper(title)?,
                language,
            })
        })
        .collect()
}

/// The original title of the work from a uniform title: the date of a collected form
/// (`Works. English. 1987`) and, for a translation, the language (`Untergang des Abendlandes.
/// English`) are removed.
fn original_title(uniform: &str, translated: bool) -> Option<String> {
    let mut parts: Vec<&str> = uniform.trim_end_matches('.').split(". ").collect();
    if parts.len() > 1
        && parts
            .last()
            .is_some_and(|part| part.chars().all(|c| c.is_ascii_digit()))
    {
        parts.pop();
    }
    if translated && parts.len() > 1 {
        parts.pop();
    }
    non_empty(&parts.join(". "))
}

/// The ISO 639-2 codes of the edition's languages, or with `original` those of the languages
/// it was translated from.
fn languages(mods: &Element, original: bool) -> Vec<String> {
    mods.elements_named(MODS, "language")
        .filter(|language| {
            (language.attribute(None, "objectPart") == Some("translation")) == original
        })
        .flat_map(|language| language.elements_named(MODS, "languageTerm"))
        .filter(|term| term.attribute(None, "type") == Some("code"))
        .filter_map(Element::trimmed_text)
        .collect()
}

/// The names of the record: the primary name is the work's creator, an author unless its role
/// says otherwise; the others are the edition's contributors, with the role the record states.
fn names(mods: &Element) -> (Vec<Contributor>, Vec<Contributor>) {
    let mut creators = Vec::new();
    let mut contributors = Vec::new();
    for name in mods.elements_named(MODS, "name") {
        let Some(mut contributor) = contributor(name) else {
            continue;
        };
        if name.attribute(None, "usage") == Some("primary") {
            contributor.role = contributor.role.or(Some(Role::Author));
            creators.push(contributor);
        } else {
            contributors.push(contributor);
        }
    }
    (creators, contributors)
}

fn contributor(name: &Element) -> Option<Contributor> {
    let parts: Vec<&Element> = name.elements_named(MODS, "namePart").collect();
    let plain: Vec<String> = parts
        .iter()
        .filter(|part| {
            part.attribute(None, "type")
                .is_none_or(|kind| kind == "termsOfAddress")
        })
        .filter_map(|part| part.trimmed_text())
        .collect();
    let base = clean_name(&plain.join(" "))?;
    let date = parts
        .iter()
        .find(|part| part.attribute(None, "type") == Some("date"))
        .and_then(|part| part.trimmed_text());
    let role = name
        .elements_named(MODS, "role")
        .flat_map(|role| role.elements_named(MODS, "roleTerm"))
        .find_map(|term| {
            let text = term.trimmed_text()?;
            match term.attribute(None, "type") {
                Some("code") => Role::from_code(&text),
                _ => Role::from_label(&text),
            }
        });
    Some(Contributor {
        authorized_name: Some(match date {
            Some(date) => format!("{base}, {date}"),
            None => base.clone(),
        }),
        lc_uri: name
            .attribute(None, "valueURI")
            .filter(|uri| uri.starts_with(LC_URI_PREFIX))
            .map(str::to_owned),
        ..Contributor::new(&base, role)
    })
}

fn series(mods: &Element) -> Option<Series> {
    let title = mods
        .elements_named(MODS, "relatedItem")
        .find(|item| item.attribute(None, "type") == Some("series"))?
        .element(MODS, "titleInfo")?;
    Some(Series {
        title: title.element(MODS, "title")?.trimmed_text()?,
        number: title
            .element(MODS, "partNumber")
            .and_then(Element::trimmed_text),
    })
}

fn identifiers(mods: &Element) -> Vec<Identifier> {
    let mut found: Vec<Identifier> = Vec::new();
    for identifier in mods.elements_named(MODS, "identifier") {
        let Some(text) = identifier.trimmed_text() else {
            continue;
        };
        let parsed: Vec<Identifier> = match identifier.attribute(None, "type") {
            Some("isbn") => isbn::extract(&text)
                .into_iter()
                .map(|value| Identifier {
                    scheme: IdentifierScheme::Isbn13,
                    value,
                })
                .collect(),
            Some("lccn") => vec![Identifier {
                scheme: IdentifierScheme::Lccn,
                value: text,
            }],
            Some("oclc") => vec![Identifier {
                scheme: IdentifierScheme::Oclc,
                value: text,
            }],
            _ => Vec::new(),
        };
        for identifier in parsed {
            if !found.contains(&identifier) {
                found.push(identifier);
            }
        }
    }
    found
}

/// The LCC and DDC numbers, the LCSH headings with subdivisions joined by `--`, and the LCGFT
/// terms of subjects and genres.
fn classifications(mods: &Element) -> Vec<(ClassificationScheme, String)> {
    let mut found = Vec::new();
    for element in mods.elements() {
        let authority = element.attribute(None, "authority");
        let entry = match (element.name.as_str(), authority) {
            ("classification", Some("lcc")) => element
                .trimmed_text()
                .map(|value| (ClassificationScheme::Lcc, value)),
            ("classification", Some("ddc")) => element
                .trimmed_text()
                .map(|value| (ClassificationScheme::Ddc, value)),
            ("subject", Some("lcsh")) => {
                heading(element).map(|value| (ClassificationScheme::Lcsh, value))
            }
            ("subject", Some("lcgft")) => {
                heading(element).map(|value| (ClassificationScheme::Lcgft, value))
            }
            ("genre", Some("lcgft")) => element
                .trimmed_text()
                .map(|value| (ClassificationScheme::Lcgft, value)),
            _ => None,
        };
        found.extend(entry);
    }
    found
}

fn heading(subject: &Element) -> Option<String> {
    let parts: Vec<String> = subject
        .elements()
        .filter(|part| {
            part.namespace.as_deref() == Some(MODS) && SUBDIVISIONS.contains(&part.name.as_str())
        })
        .filter_map(Element::trimmed_text)
        .collect();
    (!parts.is_empty()).then(|| parts.join("--"))
}

/// The text of the first element at `path` below `element`.
fn descendant_text(element: &Element, path: &[&str]) -> Option<String> {
    let (first, rest) = path.split_first()?;
    element.elements_named(MODS, first).find_map(|child| {
        if rest.is_empty() {
            child.trimmed_text()
        } else {
            descendant_text(child, rest)
        }
    })
}

#[cfg(test)]
mod tests {
    use wiremock::matchers::{method, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::core::model::edition::Classification;
    use crate::sources::http::client;
    use crate::sources::testing::fixture;

    fn named(name: &str, authorized: &str, role: Option<Role>) -> Contributor {
        Contributor {
            authorized_name: Some(authorized.into()),
            ..Contributor::new(name, role)
        }
    }

    fn loc(scheme: ClassificationScheme, value: &str) -> Classification {
        Classification {
            scheme,
            value: value.into(),
            source: Some("loc".into()),
        }
    }

    fn identifier(scheme: IdentifierScheme, value: &str) -> Identifier {
        Identifier {
            scheme,
            value: value.into(),
        }
    }

    async fn server() -> MockServer {
        let server = MockServer::start().await;
        let routes = [
            ("bath.isbn=9780195066340", "loc-sru-isbn-9780195066340.xml"),
            (
                "dc.title=\"the prose edda\" and dc.creator=\"snorri\"",
                "loc-sru-lccn-2007296350.xml",
            ),
        ];
        for (query, file) in routes {
            Mock::given(method("GET"))
                .and(query_param("query", query))
                .and(query_param("recordSchema", "mods"))
                .and(query_param("operation", "searchRetrieve"))
                .respond_with(ResponseTemplate::new(200).set_body_string(fixture(file)))
                .mount(&server)
                .await;
        }
        server
    }

    #[tokio::test]
    async fn lookup_isbn_reads_the_mods_record() {
        let server = server().await;
        let records = Loc::new(client(None).unwrap(), &server.uri())
            .lookup_isbn("9780195066340")
            .await
            .unwrap();
        let expected = SourceRecord {
            source: SourceName::Loc,
            work: WorkRecord {
                original_title: Some("Untergang des Abendlandes".into()),
                original_language: Some("ger".into()),
                creators: vec![named(
                    "Spengler, Oswald",
                    "Spengler, Oswald, 1880-1936",
                    Some(Role::Author),
                )],
                ..WorkRecord::default()
            },
            edition: EditionRecord {
                title: Some("The decline of the West".into()),
                subtitle: None,
                language: Some("eng".into()),
                publisher: Some("Oxford University Press".into()),
                place: Some("New York".into()),
                year: Some(1991),
                edition_statement: None,
                pages: Some(414),
                series: Some(Series {
                    title: "Oxford paperbacks".into(),
                    number: None,
                }),
                contributors: vec![
                    named("Werner, Helmut", "Werner, Helmut", None),
                    named("Helps, Arthur", "Helps, Arthur", None),
                    named(
                        "Atkinson, Charles Francis",
                        "Atkinson, Charles Francis, 1880-",
                        None,
                    ),
                ],
                identifiers: vec![
                    identifier(IdentifierScheme::Isbn13, "9780195067514"),
                    identifier(IdentifierScheme::Isbn13, "9780195066340"),
                    identifier(IdentifierScheme::Lccn, "90041662"),
                ],
                classifications: vec![
                    loc(ClassificationScheme::Lcsh, "Civilization--History"),
                    loc(ClassificationScheme::Lcc, "CB83 .S63 1991"),
                    loc(ClassificationScheme::Ddc, "909"),
                ],
                cover_url: None,
            },
        };
        assert_eq!(records, [expected]);
    }

    #[tokio::test]
    async fn search_reads_a_record_without_a_primary_name() {
        let server = server().await;
        let records = Loc::new(client(None).unwrap(), &server.uri())
            .search("the prose edda", Some("snorri"))
            .await
            .unwrap();
        let record = &records[0];
        assert_eq!(
            (
                records.len(),
                record.work.original_title.as_deref(),
                record.work.original_language.as_deref(),
                record.work.creators.len(),
                record.edition.title.as_deref(),
                record.edition.subtitle.as_deref(),
                record.edition.contributors.clone(),
                record.edition.classifications.clone(),
            ),
            (
                1,
                Some("Edda Snorra Sturlusonar"),
                Some("ice"),
                0,
                Some("The prose Edda"),
                Some("Norse mythology"),
                vec![
                    named("Snorri Sturluson", "Snorri Sturluson, 1179?-1241", None),
                    named("Byock, Jesse L.", "Byock, Jesse L.", None),
                ],
                vec![
                    loc(ClassificationScheme::Lcsh, "Mythology, Norse"),
                    loc(ClassificationScheme::Lcsh, "Scalds and scaldic poetry"),
                    loc(ClassificationScheme::Lcc, "PT7313.E5 B96 2005"),
                ],
            )
        );
    }

    #[test]
    fn mods_roles_uris_and_genre_terms_are_read() {
        let mods = xml::parse(
            r#"<mods xmlns="http://www.loc.gov/mods/v3">
  <titleInfo><title>Poems</title></titleInfo>
  <titleInfo type="alternative"><title>Collected poems</title></titleInfo>
  <titleInfo type="translated" lang="fre"><nonSort>Les </nonSort><title>poèmes</title></titleInfo>
  <language><languageTerm type="code" authority="iso639-2b">eng</languageTerm></language>
  <name type="personal" usage="primary" valueURI="http://id.loc.gov/authorities/names/n1">
    <namePart>Poet, A.</namePart>
    <role><roleTerm type="code" authority="marcrelator">edc</roleTerm></role>
  </name>
  <name type="personal"><namePart>Translator, B.</namePart><role><roleTerm type="text">translator.</roleTerm></role></name>
  <name type="personal" valueURI="http://example.org/x"><namePart>Other, C.</namePart></name>
  <name type="personal"><namePart type="date">1900-</namePart></name>
  <genre authority="lcgft">Poetry</genre>
  <subject authority="lcgft"><genre>Sonnets</genre></subject>
  <subject authority="lcsh"><name><namePart>Homer</namePart></name><topic>Criticism</topic></subject>
  <subject authority="fast"><topic>Ignored</topic></subject>
  <originInfo><publisher>Old Press</publisher><dateIssued encoding="marc">1999</dateIssued><dateIssued>[c2001]</dateIssued><edition>2nd ed.</edition></originInfo>
  <relatedItem type="series"><titleInfo><title>Series</title><partNumber>4</partNumber></titleInfo></relatedItem>
  <identifier type="isbn">0195066340 (pbk.)</identifier>
  <identifier type="oclc">123</identifier>
</mods>"#,
        )
        .unwrap();
        let record = record(&mods);
        assert_eq!(
            record.work.titles,
            [
                WorkTitle {
                    title: "Collected poems".into(),
                    language: Some("eng".into()),
                },
                WorkTitle {
                    title: "Les poèmes".into(),
                    language: Some("fre".into()),
                },
            ]
        );
        assert_eq!(
            (
                record.work.creators,
                record.edition.contributors,
                record.edition.classifications,
                record.edition.publisher.as_deref(),
                record.edition.year,
                record.edition.edition_statement.as_deref(),
                record.edition.series,
                record.edition.identifiers,
            ),
            (
                vec![Contributor {
                    lc_uri: Some("http://id.loc.gov/authorities/names/n1".into()),
                    ..named("Poet, A.", "Poet, A.", Some(Role::EditorOfCompilation))
                }],
                vec![
                    named("Translator, B.", "Translator, B.", Some(Role::Translator)),
                    named("Other, C.", "Other, C.", None),
                ],
                vec![
                    loc(ClassificationScheme::Lcgft, "Poetry"),
                    loc(ClassificationScheme::Lcgft, "Sonnets"),
                    loc(ClassificationScheme::Lcsh, "Homer--Criticism"),
                ],
                Some("Old Press"),
                Some(2001),
                Some("2nd ed."),
                Some(Series {
                    title: "Series".into(),
                    number: Some("4".into())
                }),
                vec![
                    identifier(IdentifierScheme::Isbn13, "9780195066340"),
                    identifier(IdentifierScheme::Oclc, "123"),
                ],
            )
        );
    }

    #[test]
    fn original_titles_drop_the_date_and_the_translation_language() {
        let cases = [
            (
                "Untergang des Abendlandes. English",
                true,
                Some("Untergang des Abendlandes"),
            ),
            ("Works. English. 1987", true, Some("Works")),
            ("Beowulf", true, Some("Beowulf")),
            ("Iliad.", false, Some("Iliad")),
            ("Works. 1987", false, Some("Works")),
        ];
        for (uniform, translated, expected) in cases {
            assert_eq!(
                original_title(uniform, translated).as_deref(),
                expected,
                "{uniform}"
            );
        }
    }

    #[tokio::test]
    async fn an_empty_result_and_a_malformed_response_are_distinguished() {
        let server = MockServer::start().await;
        Mock::given(query_param("query", "bath.isbn=9780000000002"))
            .respond_with(ResponseTemplate::new(200).set_body_string(
                r#"<zs:searchRetrieveResponse xmlns:zs="http://www.loc.gov/zing/srw/"><zs:numberOfRecords>0</zs:numberOfRecords></zs:searchRetrieveResponse>"#,
            ))
            .mount(&server)
            .await;
        Mock::given(query_param("query", "bath.isbn=9780195066340"))
            .respond_with(ResponseTemplate::new(200).set_body_string("<zs:searchRetrieveResponse"))
            .mount(&server)
            .await;
        let source = Loc::new(client(None).unwrap(), &server.uri());
        assert_eq!(source.lookup_isbn("9780000000002").await.unwrap(), []);
        assert!(matches!(
            source.lookup_isbn("9780195066340").await,
            Err(SourceError::Xml { .. })
        ));
    }
}
