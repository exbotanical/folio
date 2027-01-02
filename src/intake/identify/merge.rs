//! The merge of every source's records for one file into one candidate. Records are read in
//! order of precedence, the Library of Congress first, then Open Library, then Wikidata: each
//! value comes from the first record that has it, so LC's uniform title, authorized names, and
//! classifications win and Open Library fills the gaps, such as the cover and the first
//! publication. People named by several records are merged, and each keeps the first role that
//! any record states.

use crate::core::model::edition::{Classification, ClassificationScheme, Identifier};
use crate::sources::locnames::NameAuthority;
use crate::sources::{Contributor, EditionRecord, SourceName, SourceRecord, WorkRecord};

use super::{Candidate, agreement, same_person};

/// The edition classification schemes, in the order a candidate lists them.
const EDITION_SCHEMES: [ClassificationScheme; 4] = [
    ClassificationScheme::Lcc,
    ClassificationScheme::Lcsh,
    ClassificationScheme::Lcgft,
    ClassificationScheme::Ddc,
];

/// Merges the records into one candidate, or returns `None` when there are none.
#[must_use]
pub fn merge(records: &[SourceRecord]) -> Option<Candidate> {
    let mut ordered: Vec<&SourceRecord> = records.iter().collect();
    ordered.sort_by_key(|record| precedence(record.source));
    if ordered.is_empty() {
        return None;
    }
    let works: Vec<&WorkRecord> = ordered.iter().map(|record| &record.work).collect();
    let editions: Vec<&EditionRecord> = ordered.iter().map(|record| &record.edition).collect();
    let mut sources: Vec<SourceName> = ordered.iter().map(|record| record.source).collect();
    sources.dedup();
    Some(Candidate {
        work: merge_work(&works),
        edition: merge_edition(&editions),
        sources,
    })
}

/// Gives `contributor` the authorized form and URI of the heading whose name agrees with its
/// name most closely, the first of equals, unless it already has an authorized form.
pub fn authorize(contributor: &mut Contributor, authorities: &[NameAuthority]) {
    if contributor.authorized_name.is_some() {
        return;
    }
    let best = authorities
        .iter()
        .filter_map(|authority| Some((agreement(&contributor.name, &authority.label)?, authority)))
        .rev()
        .max_by_key(|(agreement, _)| *agreement);
    if let Some((_, authority)) = best {
        contributor.authorized_name = Some(authority.label.clone());
        contributor.lc_uri = Some(authority.uri.clone());
    }
}

fn precedence(source: SourceName) -> u8 {
    match source {
        SourceName::Loc => 0,
        SourceName::OpenLibrary => 1,
        SourceName::Wikidata => 2,
    }
}

fn merge_work(works: &[&WorkRecord]) -> WorkRecord {
    WorkRecord {
        original_title: first(works, |work| &work.original_title),
        title: first(works, |work| &work.title),
        titles: union(works.iter().flat_map(|work| &work.titles)),
        original_language: first(works, |work| &work.original_language),
        first_published: first(works, |work| &work.first_published),
        creators: people(works.iter().flat_map(|work| &work.creators)),
        classifications: union(works.iter().flat_map(|work| &work.classifications)),
        openlibrary_id: first(works, |work| &work.openlibrary_id),
        wikidata_id: first(works, |work| &work.wikidata_id),
    }
}

fn merge_edition(editions: &[&EditionRecord]) -> EditionRecord {
    EditionRecord {
        title: first(editions, |edition| &edition.title),
        subtitle: first(editions, |edition| &edition.subtitle),
        language: first(editions, |edition| &edition.language),
        publisher: first(editions, |edition| &edition.publisher),
        place: first(editions, |edition| &edition.place),
        year: editions.iter().find_map(|edition| edition.year),
        edition_statement: first(editions, |edition| &edition.edition_statement),
        pages: editions.iter().find_map(|edition| edition.pages),
        series: first(editions, |edition| &edition.series),
        contributors: people(editions.iter().flat_map(|edition| &edition.contributors)),
        identifiers: union::<Identifier>(editions.iter().flat_map(|edition| &edition.identifiers)),
        classifications: classifications(editions),
        cover_url: first(editions, |edition| &edition.cover_url),
    }
}

fn first<R, T: Clone>(records: &[&R], field: impl Fn(&R) -> &Option<T>) -> Option<T> {
    records.iter().find_map(|record| field(record).clone())
}

fn union<'a, T: Clone + PartialEq + 'a>(values: impl Iterator<Item = &'a T>) -> Vec<T> {
    let mut unique: Vec<T> = Vec::new();
    for value in values {
        if !unique.contains(value) {
            unique.push(value.clone());
        }
    }
    unique
}

/// For each scheme, every value of the first record that has any value of it.
fn classifications(editions: &[&EditionRecord]) -> Vec<Classification> {
    EDITION_SCHEMES
        .iter()
        .flat_map(|scheme| {
            let of_scheme = |edition: &&EditionRecord| -> Vec<Classification> {
                edition
                    .classifications
                    .iter()
                    .filter(|classification| classification.scheme == *scheme)
                    .cloned()
                    .collect()
            };
            editions
                .iter()
                .map(of_scheme)
                .find(|values| !values.is_empty())
                .unwrap_or_default()
        })
        .collect()
}

/// The people in order of first mention, each merged with the later mentions of the same
/// person: the earlier record's values win and the later ones fill what it lacks.
fn people<'a>(mentions: impl Iterator<Item = &'a Contributor>) -> Vec<Contributor> {
    let mut merged: Vec<Contributor> = Vec::new();
    for mention in mentions {
        let matching = merged.iter_mut().find(|person| {
            same_person(&person.name, &mention.name)
                && (person.role.is_none() || mention.role.is_none() || person.role == mention.role)
        });
        match matching {
            Some(person) => {
                person.role = person.role.or(mention.role);
                fill(
                    &mut person.authorized_name,
                    mention.authorized_name.as_ref(),
                );
                fill(&mut person.lc_uri, mention.lc_uri.as_ref());
                fill(&mut person.wikidata_id, mention.wikidata_id.as_ref());
            }
            None => merged.push(mention.clone()),
        }
    }
    merged
}

fn fill(target: &mut Option<String>, value: Option<&String>) {
    if target.is_none() {
        *target = value.cloned();
    }
}

#[cfg(test)]
mod tests {
    use wiremock::matchers::{path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::core::model::edition::IdentifierScheme;
    use crate::core::model::role::Role;
    use crate::sources::Source;
    use crate::sources::http::client;
    use crate::sources::loc::Loc;
    use crate::sources::openlibrary::OpenLibrary;
    use crate::sources::testing::fixture;
    use crate::sources::wikidata::Wikidata;

    /// The records that the three sources return for ISBN 9780195066340, from the recorded
    /// responses.
    async fn recorded() -> Vec<SourceRecord> {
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
            (
                "/isbn/9780195066340.json",
                "openlibrary-edition-OL1881063M.json",
            ),
        ];
        for (route, file) in routes {
            Mock::given(path(route))
                .respond_with(ResponseTemplate::new(200).set_body_string(fixture(file)))
                .mount(&server)
                .await;
        }
        let bodies = [
            (
                "query",
                "bath.isbn=9780195066340",
                "loc-sru-isbn-9780195066340.xml",
            ),
            ("format", "json", "wikidata-work-Q854921.json"),
        ];
        for (key, value, file) in bodies {
            Mock::given(path("/"))
                .and(query_param(key, value))
                .respond_with(ResponseTemplate::new(200).set_body_string(fixture(file)))
                .mount(&server)
                .await;
        }
        let client = client(None).unwrap();
        let openlibrary =
            OpenLibrary::new(client.clone(), &server.uri(), "https://covers.test", true);
        let loc = Loc::new(client.clone(), &server.uri());
        let wikidata = Wikidata::new(client, &server.uri());
        let mut records = openlibrary.lookup_isbn("9780195066340").await.unwrap();
        records.extend(loc.lookup_isbn("9780195066340").await.unwrap());
        records.extend(
            wikidata
                .work(Some("OL3392002W"), Some("9780195066340"))
                .await
                .unwrap(),
        );
        records
    }

    fn roles(people: &[Contributor]) -> Vec<(&str, Option<Role>, Option<&str>)> {
        people
            .iter()
            .map(|person| {
                (
                    person.name.as_str(),
                    person.role,
                    person.authorized_name.as_deref(),
                )
            })
            .collect()
    }

    #[tokio::test]
    async fn lc_wins_for_titles_names_and_classifications_and_open_library_fills_gaps() {
        let candidate = merge(&recorded().await).unwrap();
        let schemes: Vec<(ClassificationScheme, &str, Option<&str>)> = candidate
            .edition
            .classifications
            .iter()
            .map(|c| (c.scheme, c.value.as_str(), c.source.as_deref()))
            .collect();
        assert_eq!(
            (
                candidate.work.original_title.as_deref(),
                candidate.work.original_language.as_deref(),
                candidate.work.first_published.as_deref(),
                candidate.work.openlibrary_id.as_deref(),
                candidate.work.wikidata_id.as_deref(),
                candidate.edition.title.as_deref(),
                candidate.edition.place.as_deref(),
                candidate.edition.edition_statement.as_deref(),
                candidate.edition.cover_url.as_deref(),
            ),
            (
                Some("Untergang des Abendlandes"),
                Some("ger"),
                Some("1920"),
                Some("OL3392002W"),
                Some("Q854921"),
                Some("The decline of the West"),
                Some("New York"),
                Some("An Abridged Edition"),
                Some("https://covers.test/b/id/121686-L.jpg"),
            )
        );
        assert_eq!(
            roles(&candidate.work.creators),
            [(
                "Spengler, Oswald",
                Some(Role::Author),
                Some("Spengler, Oswald, 1880-1936")
            )]
        );
        assert_eq!(
            candidate.work.creators[0].wikidata_id.as_deref(),
            Some("Q57112")
        );
        assert_eq!(
            roles(&candidate.edition.contributors),
            [
                ("Werner, Helmut", Some(Role::Editor), Some("Werner, Helmut")),
                ("Helps, Arthur", None, Some("Helps, Arthur")),
                (
                    "Atkinson, Charles Francis",
                    Some(Role::Translator),
                    Some("Atkinson, Charles Francis, 1880-")
                ),
                ("H. Stuart Hughes", Some(Role::WriterOfIntroduction), None),
            ]
        );
        assert_eq!(
            schemes,
            [
                (ClassificationScheme::Lcc, "CB83 .S63 1991", Some("loc")),
                (
                    ClassificationScheme::Lcsh,
                    "Civilization--History",
                    Some("loc")
                ),
                (ClassificationScheme::Ddc, "909", Some("loc")),
            ]
        );
        assert_eq!(
            (
                candidate.work.classifications.len(),
                candidate
                    .edition
                    .identifiers
                    .iter()
                    .filter(|i| i.scheme == IdentifierScheme::Olid)
                    .count(),
            ),
            (4, 1)
        );
    }

    #[test]
    fn open_library_classifications_fill_a_scheme_that_lc_lacks() {
        let record = |source, scheme, value: &str| {
            let mut record = SourceRecord::new(source);
            let classification = record.classification(scheme, value);
            record.edition.classifications.push(classification);
            record
        };
        let records = [
            record(SourceName::OpenLibrary, ClassificationScheme::Ddc, "909"),
            record(
                SourceName::OpenLibrary,
                ClassificationScheme::Lcc,
                "CB83.S63",
            ),
            record(SourceName::Loc, ClassificationScheme::Lcc, "CB83 .S63 1991"),
        ];
        let values: Vec<(String, Option<String>)> = merge(&records)
            .unwrap()
            .edition
            .classifications
            .into_iter()
            .map(|c| (c.value, c.source))
            .collect();
        assert_eq!(
            values,
            [
                ("CB83 .S63 1991".to_owned(), Some("loc".to_owned())),
                ("909".to_owned(), Some("openlibrary".to_owned())),
            ]
        );
    }

    #[test]
    fn people_with_different_roles_stay_apart() {
        let mut first = SourceRecord::new(SourceName::Loc);
        first.edition.contributors =
            vec![Contributor::new("Lattimore, Richmond", Some(Role::Editor))];
        let mut second = SourceRecord::new(SourceName::OpenLibrary);
        second.edition.contributors = vec![
            Contributor::new("Richmond Lattimore", Some(Role::Translator)),
            Contributor::new("Richmond Lattimore", Some(Role::Editor)),
        ];
        let candidate = merge(&[second, first]).unwrap();
        assert_eq!(
            roles(&candidate.edition.contributors),
            [
                ("Lattimore, Richmond", Some(Role::Editor), None),
                ("Richmond Lattimore", Some(Role::Translator), None),
            ]
        );
    }

    #[test]
    fn a_candidate_names_each_source_of_its_records_once_in_order_of_precedence() {
        let records = [
            SourceRecord::new(SourceName::OpenLibrary),
            SourceRecord::new(SourceName::Loc),
            SourceRecord::new(SourceName::OpenLibrary),
        ];
        assert_eq!(
            merge(&records).unwrap().sources,
            [SourceName::Loc, SourceName::OpenLibrary]
        );
    }

    #[test]
    fn no_records_merge_to_nothing() {
        assert_eq!(merge(&[]), None);
    }

    #[test]
    fn authorize_takes_the_first_heading_for_the_same_person() {
        let authorities = [
            NameAuthority {
                label: "Hughes, Howard, 1905-1976".into(),
                uri: "http://id.loc.gov/authorities/names/n1".into(),
            },
            NameAuthority {
                label: "Hughes, H. Stuart (Henry Stuart), 1916-1999".into(),
                uri: "http://id.loc.gov/authorities/names/n2".into(),
            },
        ];
        let mut unknown = Contributor::new("H. Stuart Hughes", Some(Role::WriterOfIntroduction));
        let mut known = Contributor {
            authorized_name: Some("Hughes, H. Stuart".into()),
            ..unknown.clone()
        };
        let mut unmatched = Contributor::new("Helmut Werner", None);
        authorize(&mut unknown, &authorities);
        authorize(&mut known, &authorities);
        authorize(&mut unmatched, &authorities);
        assert_eq!(
            [unknown, known, unmatched].map(|person| (person.authorized_name, person.lc_uri)),
            [
                (
                    Some("Hughes, H. Stuart (Henry Stuart), 1916-1999".into()),
                    Some("http://id.loc.gov/authorities/names/n2".into())
                ),
                (Some("Hughes, H. Stuart".into()), None),
                (None, None),
            ]
        );
    }
}
