use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

const DEFAULT_LIMIT: u32 = 50;
const MAX_LIMIT: u32 = 200;

/// The page of a catalogue list to return, and the search that filters it.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListQuery {
    /// Lists only the entries of the works whose titles, edition titles, or contributors' names
    /// contain every word as a word prefix.
    q: Option<String>,
    /// The count of entries to skip; 0 when absent.
    #[serde(default)]
    offset: u32,
    /// The most entries to return, at most 200; 50 when absent.
    limit: Option<u32>,
}

impl ListQuery {
    pub fn query(&self) -> Option<&str> {
        self.q.as_deref()
    }

    pub fn offset(&self) -> u32 {
        self.offset
    }

    pub fn limit(&self) -> u32 {
        limit(self.limit)
    }
}

/// The most entries of a page: `requested`, at most 200, or 50 when absent.
pub fn limit(requested: Option<u32>) -> u32 {
    requested.unwrap_or(DEFAULT_LIMIT).min(MAX_LIMIT)
}

/// One page of a list.
#[derive(Debug, Serialize, ToSchema)]
pub struct PageView<T> {
    /// The count of entries in the whole list.
    pub total: u32,
    pub entries: Vec<T>,
}
