use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::contribution::Contribution;
use super::subject::AssignmentSource;
use super::work::WorkId;
use crate::core::fields::FieldValues;

/// The key of a stored edition.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    sqlx::Type,
    Serialize,
    Deserialize,
    ToSchema,
)]
#[sqlx(transparent)]
#[serde(transparent)]
pub struct EditionId(pub i64);

/// The key of a stored volume or issue of an edition.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    sqlx::Type,
    Serialize,
    Deserialize,
    ToSchema,
)]
#[sqlx(transparent)]
#[serde(transparent)]
pub struct PartId(pub i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type, Serialize, Deserialize, ToSchema)]
#[sqlx(rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum IdentifierScheme {
    Isbn13,
    Isbn10,
    Lccn,
    Oclc,
    Olid,
    Doi,
    Issn,
    /// The Amazon Standard Identification Number.
    Asin,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Identifier {
    pub scheme: IdentifierScheme,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type, Serialize, Deserialize, ToSchema)]
#[sqlx(rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum ClassificationScheme {
    Lcc,
    Lcsh,
    Lcgft,
    Ddc,
    WikidataGenre,
    /// The label of a Wikidata main subject (P921).
    WikidataSubject,
}

/// A classification value that a source assigned, which the genre rules read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Classification {
    pub scheme: ClassificationScheme,
    pub value: String,
    /// The source the value came from, such as `loc` or `openlibrary`.
    pub source: Option<String>,
}

/// A series that an edition belongs to, with the edition's number in it as printed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Series {
    pub title: String,
    pub number: Option<String>,
}

/// A volume or issue of an edition, such as `v. 1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Part {
    pub designation: String,
    pub title: Option<String>,
}

/// A published expression of a work: its title as printed, its publication, and its
/// contributors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Edition {
    pub work: WorkId,
    pub title_proper: String,
    pub subtitle: Option<String>,
    /// The count of leading characters that sorting skips, such as 4 for `The `.
    #[serde(default)]
    pub non_filing: u32,
    pub language: Option<String>,
    pub translated_from: Option<String>,
    /// Whether the edition is a translation.
    #[serde(default)]
    pub is_translation: bool,
    /// Whether the rules or a person decided `is_translation`; re-evaluating the rules replaces
    /// only a rule's decision.
    #[serde(default)]
    pub translation_source: AssignmentSource,
    pub publisher: Option<String>,
    pub place: Option<String>,
    pub year: Option<i32>,
    pub edition_statement: Option<String>,
    /// The page count, which the form rules read.
    #[serde(default)]
    pub pages: Option<u32>,
    pub series_title: Option<String>,
    pub series_number: Option<String>,
    pub notes: Option<String>,
    /// The URL of a cover image, such as one that Open Library serves.
    pub cover_url: Option<String>,
    #[serde(default)]
    #[schema(value_type = Object)]
    pub fields: FieldValues,
    #[serde(default)]
    pub identifiers: Vec<Identifier>,
    /// The contributions in order of position; their roles are every role but the work's.
    #[serde(default)]
    pub contributions: Vec<Contribution>,
    /// The classifications in the order the source gave them.
    #[serde(default)]
    pub classifications: Vec<Classification>,
}

impl Edition {
    /// An edition of `work` with the title and every other value empty.
    #[must_use]
    pub fn new(work: WorkId, title_proper: &str) -> Self {
        Self {
            work,
            title_proper: title_proper.to_owned(),
            subtitle: None,
            non_filing: 0,
            language: None,
            translated_from: None,
            is_translation: false,
            translation_source: AssignmentSource::Rule,
            publisher: None,
            place: None,
            year: None,
            edition_statement: None,
            pages: None,
            series_title: None,
            series_number: None,
            notes: None,
            cover_url: None,
            fields: FieldValues::new(),
            identifiers: Vec::new(),
            contributions: Vec::new(),
            classifications: Vec::new(),
        }
    }
}
