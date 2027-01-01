use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::work::WorkId;

/// The key of a stored intake entry.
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
pub struct IntakeId(pub i64);

/// Where an intake entry came from: a file in an inbox folder, or a capture from the phone app
/// or the manager's physical-item form.
#[derive(Debug, Clone, PartialEq)]
pub enum IntakeOrigin {
    Inbox {
        path: String,
        /// The lowercase hexadecimal SHA-256 of the file when it was scanned.
        sha256: String,
    },
    Capture {
        /// The key that the client gives the capture, which makes a repeated upload a no-op.
        uuid: Uuid,
        payload: Value,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type, Serialize, Deserialize, ToSchema)]
#[sqlx(rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum IntakeStatus {
    Pending,
    Identified,
    Review,
    Applied,
    Rejected,
}

/// A file or capture waiting to be identified and applied to the catalogue.
#[derive(Debug, Clone, PartialEq)]
pub struct IntakeEntry {
    pub origin: IntakeOrigin,
    pub status: IntakeStatus,
    pub proposal: Option<Value>,
    pub error: Option<String>,
}

/// A stored intake entry with the times it was created and last changed.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredIntakeEntry {
    pub id: IntakeId,
    pub entry: IntakeEntry,
    /// The work that applying the entry filed it under, while that work exists.
    pub applied_work: Option<WorkId>,
    /// Whether folio applied the entry without a person's review.
    pub applied_automatically: bool,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}
