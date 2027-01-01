use serde_json::Value;
use time::OffsetDateTime;

/// The key of a stored intake entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, sqlx::Type)]
#[sqlx(transparent)]
pub struct IntakeId(pub i64);

/// Where an intake entry came from: a file in an inbox folder, or a capture from the phone app.
#[derive(Debug, Clone, PartialEq)]
pub enum IntakeOrigin {
    Inbox { path: String },
    Capture { payload: Value },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(rename_all = "snake_case")]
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
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}
