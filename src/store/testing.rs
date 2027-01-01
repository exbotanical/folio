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
