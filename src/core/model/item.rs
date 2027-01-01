use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;

use super::edition::{EditionId, PartId};
use super::location::LocationId;
use crate::core::fields::FieldValues;

/// The short stable key of an item, which its filename carries.
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, sqlx::Type, Serialize, Deserialize, ToSchema,
)]
#[sqlx(transparent)]
#[serde(transparent)]
pub struct ItemId(pub String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type, Serialize, Deserialize, ToSchema)]
#[sqlx(rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    File,
    Physical,
}

/// One copy of an edition, or of one part of it: a file in the archive or a physical copy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Item {
    pub edition: EditionId,
    pub part: Option<PartId>,
    pub kind: ItemKind,
    #[serde(default)]
    #[schema(value_type = Object)]
    pub fields: FieldValues,
    pub notes: Option<String>,
}

/// The file of a file item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct ItemFile {
    /// The path relative to the archive root.
    pub path: String,
    pub format: String,
    pub byte_size: u64,
    pub sha256: String,
    /// The MD5 digest of the sampled blocks that `KOReader` identifies a document by.
    pub partial_md5: String,
}

/// A stored item with its file, its location, and the times it was created and last changed.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredItem {
    pub id: ItemId,
    pub item: Item,
    pub file: Option<ItemFile>,
    pub location: Option<LocationId>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}
