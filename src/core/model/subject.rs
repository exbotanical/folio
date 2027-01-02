use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::edition::Classification;

/// Whether the genre rules or a person assigned a subject or a form. Re-evaluating the rules
/// replaces only rule assignments.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, sqlx::Type, Serialize, Deserialize, ToSchema,
)]
#[sqlx(rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum AssignmentSource {
    #[default]
    Rule,
    Manual,
}

/// A node of the configured subject tree assigned to a work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct WorkSubject {
    pub key: String,
    pub label: String,
    pub source: AssignmentSource,
    /// The classification that made the rules assign the subject.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<Classification>,
}

/// A node of the subject tree as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subject {
    pub key: String,
    pub label: String,
    pub parent: Option<String>,
}
