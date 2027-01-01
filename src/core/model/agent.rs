use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// The key of a stored agent.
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
pub struct AgentId(pub i64);

/// A person, family, or corporate body, named as the LC Name Authority File names it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, ToSchema)]
pub struct Agent {
    /// The authorized access point, such as `Spengler, Oswald, 1880-1936`.
    pub authorized_name: String,
    /// The natural-order form, such as `Oswald Spengler`.
    pub display_name: String,
    /// The inverted form without dates that filenames use, such as `Spengler, Oswald`.
    pub sort_name: String,
    pub lc_uri: Option<String>,
    pub wikidata_id: Option<String>,
    pub original_script_name: Option<String>,
    pub notes: Option<String>,
    /// Variant names, which search matches.
    #[serde(default)]
    pub aliases: Vec<String>,
}
