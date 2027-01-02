//! The common shape of what every metadata source returns for one edition and its work.

use crate::core::model::edition::{Classification, ClassificationScheme, Identifier, Series};
use crate::core::model::role::Role;
use crate::core::model::work::WorkTitle;

/// A metadata source, named in JSON as [`SourceName::as_str`] names it.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, utoipa::ToSchema,
)]
pub enum SourceName {
    #[serde(rename = "openlibrary")]
    OpenLibrary,
    #[serde(rename = "loc")]
    Loc,
    #[serde(rename = "wikidata")]
    Wikidata,
}

impl SourceName {
    /// The name that `edition_classifications.source` stores.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OpenLibrary => "openlibrary",
            Self::Loc => "loc",
            Self::Wikidata => "wikidata",
        }
    }
}

/// A person or body that a source names, with its part when the source states one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contributor {
    /// The name as the source gives it, such as `Oswald Spengler` or `Spengler, Oswald`.
    pub name: String,
    pub role: Option<Role>,
    /// The LC authorized access point, such as `Spengler, Oswald, 1880-1936`.
    pub authorized_name: Option<String>,
    pub lc_uri: Option<String>,
    pub wikidata_id: Option<String>,
}

impl Contributor {
    #[must_use]
    pub fn new(name: &str, role: Option<Role>) -> Self {
        Self {
            name: name.to_owned(),
            role,
            authorized_name: None,
            lc_uri: None,
            wikidata_id: None,
        }
    }
}

/// The work-level values of a record.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkRecord {
    /// The title in the original language, such as LC's uniform title `Untergang des
    /// Abendlandes`.
    pub original_title: Option<String>,
    /// The work's title as the source records it, in a language the source does not state.
    pub title: Option<String>,
    /// Variant and translated titles with their languages, such as `Decline of the West`.
    pub titles: Vec<WorkTitle>,
    /// The ISO 639-2 code of the language the edition was translated from.
    pub original_language: Option<String>,
    pub first_published: Option<String>,
    pub creators: Vec<Contributor>,
    /// Work-level classifications, such as the labels of Wikidata genres and main subjects.
    pub classifications: Vec<Classification>,
    /// The Open Library work ID, such as `OL3392002W`.
    pub openlibrary_id: Option<String>,
    /// The Wikidata item, such as `Q854921`.
    pub wikidata_id: Option<String>,
}

/// The edition-level values of a record.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EditionRecord {
    /// The title proper as the source records it.
    pub title: Option<String>,
    pub subtitle: Option<String>,
    /// The ISO 639-2 code of the edition's language.
    pub language: Option<String>,
    pub publisher: Option<String>,
    pub place: Option<String>,
    pub year: Option<i32>,
    pub edition_statement: Option<String>,
    /// The page count.
    pub pages: Option<u32>,
    pub series: Option<Series>,
    pub contributors: Vec<Contributor>,
    pub identifiers: Vec<Identifier>,
    /// LCC, LCSH, LCGFT, and DDC values in the order the source gives them.
    pub classifications: Vec<Classification>,
    pub cover_url: Option<String>,
}

/// One source's description of an edition and its work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceRecord {
    pub source: SourceName,
    pub work: WorkRecord,
    pub edition: EditionRecord,
}

impl SourceRecord {
    #[must_use]
    pub fn new(source: SourceName) -> Self {
        Self {
            source,
            work: WorkRecord::default(),
            edition: EditionRecord::default(),
        }
    }

    /// A classification that this record's source assigned.
    #[must_use]
    pub fn classification(&self, scheme: ClassificationScheme, value: &str) -> Classification {
        Classification {
            scheme,
            value: value.to_owned(),
            source: Some(self.source.as_str().to_owned()),
        }
    }
}
