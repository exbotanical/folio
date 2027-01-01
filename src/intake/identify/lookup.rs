//! The lookups that turn ISBNs, or a title and an author, into candidates: every enabled source
//! is asked, each failure is kept as a message, and the people of a chosen candidate get their
//! LC authorized names.

use super::Candidate;
use super::merge::{authorize, merge};
use crate::core::naming::inverted;
use crate::core::report::report;
use crate::sources::{Contributor, Source, SourceError, SourceRecord, Sources};

/// The most ISBNs that one identification looks up. A file's back pages can print the ISBNs of
/// other books, which the first few seldom are.
const MAX_ISBNS: usize = 5;

/// The candidates that the lookups found and the failures of the lookups that failed.
#[derive(Debug, Default)]
pub struct Lookup {
    pub candidates: Vec<Candidate>,
    pub errors: Vec<String>,
}

impl Lookup {
    fn keep(&mut self, result: Result<Vec<SourceRecord>, SourceError>) -> Vec<SourceRecord> {
        result.unwrap_or_else(|error| {
            self.errors.push(report(&error));
            Vec::new()
        })
    }
}

/// One candidate per ISBN that any source knows, merged from the records of every source for
/// it, the Wikidata work included.
pub async fn by_isbns(sources: &Sources, isbns: &[String]) -> Lookup {
    let mut lookup = Lookup::default();
    for isbn in isbns.iter().take(MAX_ISBNS) {
        let mut records = Vec::new();
        if let Some(openlibrary) = &sources.openlibrary {
            let found = openlibrary.lookup_isbn(isbn).await;
            records.extend(lookup.keep(found));
        }
        if let Some(loc) = &sources.loc {
            let found = loc.lookup_isbn(isbn).await;
            records.extend(lookup.keep(found));
        }
        if records.is_empty() {
            continue;
        }
        if let Some(wikidata) = &sources.wikidata {
            let work = records
                .iter()
                .find_map(|record| record.work.openlibrary_id.clone());
            let found = wikidata.work(work.as_deref(), Some(isbn)).await;
            records.extend(lookup.keep(found.map(Vec::from_iter)));
        }
        lookup.candidates.extend(merge(&records));
    }
    lookup
}

/// One candidate per record that a title search of any source returns.
pub async fn by_search(sources: &Sources, title: &str, author: Option<&str>) -> Lookup {
    let mut lookup = Lookup::default();
    let mut records = Vec::new();
    if let Some(loc) = &sources.loc {
        let found = loc.search(title, author).await;
        records.extend(lookup.keep(found));
    }
    if let Some(openlibrary) = &sources.openlibrary {
        let found = openlibrary.search(title, author).await;
        records.extend(lookup.keep(found));
    }
    lookup.candidates = records
        .iter()
        .filter_map(|record| merge(std::slice::from_ref(record)))
        .collect();
    lookup
}

/// Gives each person of the candidate without an LC authorized name the heading that
/// id.loc.gov suggests for their inverted name, and returns the failures.
pub async fn authorize_people(sources: &Sources, candidate: &mut Candidate) -> Vec<String> {
    let Some(locnames) = &sources.locnames else {
        return Vec::new();
    };
    let mut errors = Vec::new();
    let people: Vec<&mut Contributor> = candidate
        .work
        .creators
        .iter_mut()
        .chain(candidate.edition.contributors.iter_mut())
        .filter(|person| person.authorized_name.is_none())
        .collect();
    for person in people {
        match locnames.suggest(&inverted(&person.name)).await {
            Ok(authorities) => authorize(person, &authorities),
            Err(error) => errors.push(report(&error)),
        }
    }
    errors
}
