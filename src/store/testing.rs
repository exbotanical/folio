//! Fixtures that the repository tests share.

use crate::core::model::agent::Agent;

/// An agent whose every name is `name`.
pub fn agent(name: &str) -> Agent {
    Agent {
        authorized_name: name.to_owned(),
        display_name: name.to_owned(),
        sort_name: name.to_owned(),
        ..Agent::default()
    }
}

/// A case of a list test: the query, the offset, and the limit, with the total and the names of
/// the entries on the page.
pub type ListCase = (
    Option<&'static str>,
    u32,
    u32,
    (u32, &'static [&'static str]),
);
