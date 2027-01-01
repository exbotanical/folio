//! The checks that catalogue writes share: the level of each contribution's role, the form
//! vocabulary, and the status of a delete that a reference blocks.

use axum::http::StatusCode;

use crate::core::config::Config;
use crate::core::model::contribution::Contribution;
use crate::interfaces::web::error::ApiError;
use crate::store;

/// Whether each role belongs to the work, when `work_level` is set, or to the edition.
pub fn check_roles(contributions: &[Contribution], work_level: bool) -> Result<(), ApiError> {
    let level = if work_level { "work" } else { "edition" };
    match contributions
        .iter()
        .find(|contribution| contribution.role.is_work_level() != work_level)
    {
        Some(contribution) => Err(ApiError::unprocessable(format!(
            "the role {} does not belong to the {level}",
            contribution.role.code()
        ))),
        None => Ok(()),
    }
}

/// Whether a form key is in the configured vocabulary.
pub fn check_form(config: &Config, key: Option<&str>) -> Result<(), ApiError> {
    match key {
        Some(key) if !config.forms.iter().any(|rule| rule.key == key) => Err(
            ApiError::unprocessable(format!("{key} is not a configured form")),
        ),
        _ => Ok(()),
    }
}

/// The error of a delete, which is 409 Conflict when a stored row refers to the entity.
pub fn deletion(error: store::Error) -> ApiError {
    match error {
        store::Error::BrokenReference { .. } => ApiError::new(StatusCode::CONFLICT, &error),
        error => error.into(),
    }
}
