use axum::Json;
use axum::extract::State;

use crate::core::fields::FieldEntry;
use crate::core::genre::{FormsEntry, GenresEntry};
use crate::interfaces::web::AppState;

/// Lists the configured user fields.
#[utoipa::path(
    get,
    operation_id = "listFieldSettings",
    path = "/api/settings/fields",
    tag = "settings",
    responses((status = OK, body = Vec<FieldEntry>))
)]
pub async fn fields(State(state): State<AppState>) -> Json<Vec<FieldEntry>> {
    Json(state.intake.config.fields.to_entries())
}

/// Returns the configured subject tree with its seed rules.
#[utoipa::path(
    get,
    operation_id = "getGenreSettings",
    path = "/api/settings/genres",
    tag = "settings",
    responses((status = OK, body = GenresEntry))
)]
pub async fn genres(State(state): State<AppState>) -> Json<GenresEntry> {
    Json(state.intake.config.genres.to_entry())
}

/// Returns the configured form vocabulary with its mappings.
#[utoipa::path(
    get,
    operation_id = "getFormSettings",
    path = "/api/settings/forms",
    tag = "settings",
    responses((status = OK, body = FormsEntry))
)]
pub async fn forms(State(state): State<AppState>) -> Json<FormsEntry> {
    Json(state.intake.config.forms.to_entry())
}
