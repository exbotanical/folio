use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::store::Page;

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
        self.limit.unwrap_or(DEFAULT_LIMIT).min(MAX_LIMIT)
    }
}

/// One page of a list.
#[derive(Debug, Serialize, ToSchema)]
pub struct PageView<T> {
    /// The count of entries in the whole list.
    pub total: u32,
    pub entries: Vec<T>,
}

impl<T> PageView<T> {
    /// The page with each stored entry converted by `view`.
    pub fn of<S>(page: Page<S>, view: impl FnMut(S) -> T) -> Self {
        Self {
            total: page.total,
            entries: page.entries.into_iter().map(view).collect(),
        }
    }
}
