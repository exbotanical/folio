//! Metadata lookups: bibliographic sources behind one trait (Open Library, the Library of
//! Congress catalogue over SRU), the authority lookups that enrich their records (id.loc.gov
//! names, Wikidata), and Open Library's cover images, all on one HTTP client with a rate limit
//! per source.

pub mod covers;
pub mod http;
pub mod loc;
pub mod locnames;
pub mod openlibrary;
pub mod record;
pub mod wikidata;

use std::future::Future;

use crate::core::config;
use crate::core::xml::XmlError;
pub use record::{Contributor, EditionRecord, SourceName, SourceRecord, WorkRecord};

/// A failed lookup.
#[derive(Debug, thiserror::Error)]
pub enum SourceError {
    #[error("building the HTTP client")]
    Client(#[source] reqwest::Error),

    #[error("requesting {url}")]
    Request { url: String, source: reqwest::Error },

    #[error("{url} returned HTTP {status}")]
    Status { url: String, status: u16 },

    #[error("decoding the JSON from {url}")]
    Json {
        url: String,
        source: serde_json::Error,
    },

    #[error("parsing the XML from {url}")]
    Xml { url: String, source: XmlError },
}

/// A bibliographic source that finds editions by ISBN and by title and author.
pub trait Source {
    /// The records of the editions with this ISBN-13; empty when the source has none.
    fn lookup_isbn(
        &self,
        isbn: &str,
    ) -> impl Future<Output = Result<Vec<SourceRecord>, SourceError>> + Send;

    /// The records that match a title and, when given, an author's name.
    fn search(
        &self,
        title: &str,
        author: Option<&str>,
    ) -> impl Future<Output = Result<Vec<SourceRecord>, SourceError>> + Send;
}

/// The base URLs of the sources.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    pub openlibrary: String,
    pub covers: String,
    pub loc: String,
    pub locnames: String,
    pub wikidata: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            openlibrary: "https://openlibrary.org".to_owned(),
            covers: "https://covers.openlibrary.org".to_owned(),
            loc: "http://lx2.loc.gov:210/lcdb".to_owned(),
            locnames: "https://id.loc.gov".to_owned(),
            wikidata: "https://query.wikidata.org/sparql".to_owned(),
        }
    }
}

/// The sources that the configuration enables.
#[derive(Debug)]
pub struct Sources {
    pub openlibrary: Option<openlibrary::OpenLibrary>,
    /// Open Library's covers, enabled with Open Library.
    pub covers: Option<covers::Covers>,
    pub loc: Option<loc::Loc>,
    pub locnames: Option<locnames::LocNames>,
    pub wikidata: Option<wikidata::Wikidata>,
}

impl Sources {
    /// Builds the enabled sources on one client whose User-Agent carries the configured contact.
    ///
    /// # Errors
    ///
    /// Returns [`SourceError::Client`] when the HTTP client cannot be built.
    pub fn new(config: &config::Sources, endpoints: &Endpoints) -> Result<Self, SourceError> {
        let contact = config.user_agent_contact.as_deref();
        let client = http::client(contact)?;
        let identified = contact.is_some();
        Ok(Self {
            openlibrary: config.openlibrary.enabled.then(|| {
                openlibrary::OpenLibrary::new(
                    client.clone(),
                    &endpoints.openlibrary,
                    &endpoints.covers,
                    identified,
                )
            }),
            covers: config
                .openlibrary
                .enabled
                .then(|| covers::Covers::new(client.clone(), &endpoints.covers)),
            loc: config
                .loc
                .enabled
                .then(|| loc::Loc::new(client.clone(), &endpoints.loc)),
            locnames: config
                .locnames
                .enabled
                .then(|| locnames::LocNames::new(client.clone(), &endpoints.locnames)),
            wikidata: config
                .wikidata
                .enabled
                .then(|| wikidata::Wikidata::new(client, &endpoints.wikidata)),
        })
    }
}

/// The first run of four digits in a date as a source states it, such as `1991` in `c1991` or
/// `March 1991`.
pub(crate) fn year(text: &str) -> Option<i32> {
    let bytes = text.as_bytes();
    (0..bytes.len().saturating_sub(3)).find_map(|start| {
        let window = &bytes[start..start + 4];
        let bounded = |index: Option<usize>| {
            index
                .and_then(|index| bytes.get(index))
                .is_none_or(|byte| !byte.is_ascii_digit())
        };
        (window.iter().all(u8::is_ascii_digit)
            && bounded(start.checked_sub(1))
            && bounded(Some(start + 4)))
        .then(|| text[start..start + 4].parse().ok())
        .flatten()
    })
}

/// The page count of a physical description such as `xvi, 414 p. ; 21 cm` or `2 v. (xii, 800
/// pages)`: the largest number before the first `p.`, `p`, `pages`, or `pages.`.
pub(crate) fn pages(extent: &str) -> Option<u32> {
    let words: Vec<&str> = extent
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | '(' | ')' | '[' | ']' | ';'))
        .filter(|word| !word.is_empty())
        .collect();
    let end = words
        .iter()
        .position(|word| matches!(word.trim_end_matches('.'), "p" | "pages"))?;
    words[..end]
        .iter()
        .filter_map(|word| word.parse::<u32>().ok())
        .filter(|pages| *pages > 0)
        .max()
}

/// A name with surrounding whitespace, brackets, and trailing punctuation removed. A final
/// period after an initial is kept, as in `Byock, Jesse L.`.
fn clean_name(text: &str) -> Option<String> {
    let trimmed = text.trim_matches(|c: char| c.is_whitespace() || matches!(c, '[' | ']'));
    let trimmed = trimmed.trim_end_matches([',', ';', ':', ' ']);
    let before_period = trimmed.strip_suffix('.').map(|rest| {
        let mut chars = rest.chars().rev();
        let initial = chars.next().is_some_and(char::is_uppercase)
            && chars.next().is_none_or(|c| c == ' ' || c == '.');
        (rest, initial)
    });
    let name = match before_period {
        Some((rest, false)) => rest,
        _ => trimmed,
    };
    non_empty(name)
}

fn non_empty(text: &str) -> Option<String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
pub(crate) mod testing {
    use std::path::Path;

    /// The recorded response in `testdata/sources`.
    pub fn fixture(name: &str) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("testdata/sources")
            .join(name);
        std::fs::read_to_string(path).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::Source as SourceConfig;

    #[test]
    fn clean_name_keeps_the_period_of_a_final_initial() {
        let cases = [
            ("Werner, Helmut.", Some("Werner, Helmut")),
            ("Byock, Jesse L.", Some("Byock, Jesse L.")),
            ("Jesse L. Byock.", Some("Jesse L. Byock")),
            ("Spengler, Oswald,", Some("Spengler, Oswald")),
            (" [H. Stuart Hughes] ", Some("H. Stuart Hughes")),
            ("A.", Some("A.")),
            (" ; ", None),
        ];
        for (text, expected) in cases {
            assert_eq!(clean_name(text).as_deref(), expected, "{text}");
        }
    }

    #[test]
    fn pages_reads_the_largest_page_count_of_an_extent() {
        let cases = [
            ("xvi, 414 p. ; 21 cm.", Some(414)),
            ("2 v. (xii, 800 pages) ; 24 cm", Some(800)),
            ("xlviii, 443, [1] p.", Some(443)),
            ("x, 236 pages", Some(236)),
            ("1 online resource", None),
            ("0 p.", None),
            ("", None),
        ];
        for (extent, expected) in cases {
            assert_eq!(pages(extent), expected, "{extent}");
        }
    }

    #[test]
    fn year_finds_the_first_four_digit_run() {
        let cases = [
            ("1991", Some(1991)),
            ("c1991.", Some(1991)),
            ("March 5, 1991", Some(1991)),
            ("[1926]", Some(1926)),
            ("1991-05-01", Some(1991)),
            ("19910", None),
            ("no date", None),
            ("", None),
        ];
        for (text, expected) in cases {
            assert_eq!(year(text), expected, "{text}");
        }
    }

    #[test]
    fn sources_follow_the_enabled_flags() {
        let config = config::Sources {
            user_agent_contact: None,
            openlibrary: SourceConfig { enabled: true },
            loc: SourceConfig { enabled: false },
            locnames: SourceConfig { enabled: true },
            wikidata: SourceConfig { enabled: false },
        };
        let sources = Sources::new(&config, &Endpoints::default()).unwrap();
        assert_eq!(
            (
                sources.openlibrary.is_some(),
                sources.covers.is_some(),
                sources.loc.is_some(),
                sources.locnames.is_some(),
                sources.wikidata.is_some(),
            ),
            (true, true, false, true, false)
        );
    }
}
