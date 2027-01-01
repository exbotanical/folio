use serde::{Deserialize, Serialize};
use time::Date;
use utoipa::ToSchema;

use super::contribution::Contribution;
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
    /// The preferred title in the original language, without its initial article.
    pub preferred_title: String,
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
