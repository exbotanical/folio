use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// The axes that the library's tree browses by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Axis {
    /// The configured subject tree, with a node for the works without a subject.
    Subject,
    /// The authors, in order of sort name.
    Author,
    /// The configured form vocabulary.
    Form,
    /// The tree of shelf locations.
    Location,
}

/// The copies that a work is owned in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type, Serialize, Deserialize, ToSchema)]
#[sqlx(rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum Holding {
    Pdf,
    Epub,
    Physical,
    /// At least one file and at least one physical copy.
    DigitalAndPhysical,
}

/// A mark on a listed work: a kind of copy that it is owned in, or an open loan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Badge {
    Pdf,
    Epub,
    Physical,
    OnLoan,
}

/// The reading status that the library filters by, or `none` for works without one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type, Serialize, Deserialize, ToSchema)]
#[sqlx(rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum ReadingFilter {
    Want,
    Reading,
    Read,
    Abandoned,
    #[sqlx(rename = "none")]
    #[serde(rename = "none")]
    Unmarked,
}

/// The column that the library's rows are sorted by.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, sqlx::Type, Serialize, Deserialize, ToSchema,
)]
#[sqlx(rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum Sort {
    /// The preferred title.
    #[default]
    Title,
    /// The sort name of the first author.
    Author,
    /// The earliest year of the work's editions.
    Year,
    /// The time the work's first item was stored.
    Added,
}

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, sqlx::Type, Serialize, Deserialize, ToSchema,
)]
#[sqlx(rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum Order {
    #[default]
    Asc,
    Desc,
}
