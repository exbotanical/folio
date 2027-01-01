use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::agent::AgentId;
use super::role::Role;

/// An agent's part in a work or an edition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Contribution {
    pub agent: AgentId,
    pub role: Role,
}
