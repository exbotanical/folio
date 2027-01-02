use serde::{Deserialize, Serialize};
use time::Date;
use utoipa::ToSchema;

use super::contribution::Contribution;
use super::edition::Classification;
use super::loan::calendar_date;
use super::subject::AssignmentSource;
use crate::core::fields::FieldValues;

/// The key of a stored work.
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
pub struct WorkId(pub i64);

/// The kind of a work: `monograph` is a book, complete in one volume or a set number of
/// volumes; `serial`, `article`, `anthology`, `comic`, and `audio` are the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type, Serialize, Deserialize, ToSchema)]
#[sqlx(rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum WorkType {
    Monograph,
    Serial,
    Article,
    Anthology,
    Comic,
    Audio,
}

/// A work's form: a key of the configured form vocabulary, and whether the genre rules or a
/// person chose it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Form {
    pub key: String,
    pub source: AssignmentSource,
    /// The classification that made the rules choose the form. A rule form without one is the
    /// fallback of a monograph that no classification supports, which is unverified.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<Classification>,
}

impl Form {
    /// A form that a person chose.
    #[must_use]
    pub fn manual(key: &str) -> Self {
        Self {
            key: key.to_owned(),
            source: AssignmentSource::Manual,
            evidence: None,
        }
    }

    /// Whether the rules chose the form without a classification that supports it.
    #[must_use]
    pub fn unverified(&self) -> bool {
        self.source == AssignmentSource::Rule && self.evidence.is_none()
    }
}

/// A variant or translated title of a work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct WorkTitle {
    pub title: String,
    pub language: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type, Serialize, Deserialize, ToSchema)]
#[sqlx(rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum RelationKind {
    TranslationOf,
    FreeTranslationOf,
    AdaptationOf,
    Contains,
}

/// A relation from a work to another work, such as an anthology that contains it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct WorkRelation {
    pub kind: RelationKind,
    pub target: WorkId,
}

/// Where a person is in reading a work; every work starts as not read.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, sqlx::Type, Serialize, Deserialize, ToSchema,
)]
#[sqlx(rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum ReadingStatus {
    #[default]
    NotRead,
    Reading,
    Read,
    Abandoned,
}

/// A work's reading status with the dates it was started and finished, written `YYYY-MM-DD`.
/// A date needs a status other than not read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Reading {
    pub status: ReadingStatus,
    #[serde(default, with = "calendar_date::option")]
    #[schema(value_type = Option<String>, format = Date)]
    pub started: Option<Date>,
    #[serde(default, with = "calendar_date::option")]
    #[schema(value_type = Option<String>, format = Date)]
    pub finished: Option<Date>,
}

/// The intellectual content common to every edition of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Work {
    /// The title the catalogue displays, files, and names files by: the English title where one
    /// is known, else the original title.
    pub preferred_title: String,
    /// The title in the original language, such as `Untergang des Abendlandes`.
    #[serde(default)]
    pub original_title: Option<String>,
    pub original_language: Option<String>,
    /// The first publication as the source states it, such as `1918-1922`.
    pub first_published: Option<String>,
    pub work_type: WorkType,
    pub form: Option<Form>,
    pub notes: Option<String>,
    #[serde(default)]
    #[schema(value_type = Object)]
    pub fields: FieldValues,
    /// The reading status, not read unless given.
    #[serde(default)]
    pub reading: Reading,
    #[serde(default)]
    pub titles: Vec<WorkTitle>,
    /// The contributions in order of position; their roles are `aut`, `com`, `att`, or `dub`.
    #[serde(default)]
    pub contributions: Vec<Contribution>,
    /// The relations in order of position, which orders the works that an anthology contains.
    #[serde(default)]
    pub relations: Vec<WorkRelation>,
}

impl Work {
    /// A work with the title and type and every other value empty.
    #[must_use]
    pub fn new(preferred_title: &str, work_type: WorkType) -> Self {
        Self {
            preferred_title: preferred_title.to_owned(),
            original_title: None,
            original_language: None,
            first_published: None,
            work_type,
            form: None,
            notes: None,
            fields: FieldValues::new(),
            reading: Reading::default(),
            titles: Vec::new(),
            contributions: Vec::new(),
            relations: Vec::new(),
        }
    }
}
