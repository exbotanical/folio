use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// The key of a stored location.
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
pub struct LocationId(pub i64);

/// A place that holds physical items, nested under its parent, such as a shelf in a bookcase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Location {
    pub parent: Option<LocationId>,
    pub name: String,
}
