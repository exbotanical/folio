use axum::Json;
use axum::extract::State;
use serde::Serialize;
use utoipa::ToSchema;

use crate::bulk::{self, BulkChange, LastBulkChange, ValueChange};
use crate::interfaces::web::AppState;
use crate::interfaces::web::error::{ApiError, ErrorBody};

/// What an undo restored.
#[derive(Debug, Serialize, ToSchema)]
pub struct Undone {
    /// The count of works, editions, and items whose previous values were restored.
    pub rows: u32,
}

/// Lists each value that the change would set on the selected works, their editions, and their
/// items, without setting it.
#[utoipa::path(
    post,
    operation_id = "previewBulkChange",
    path = "/api/bulk/preview",
    tag = "catalogue",
    request_body = BulkChange,
    responses(
        (status = OK, body = Vec<ValueChange>),
        (status = NOT_FOUND, body = ErrorBody, description = "A selected work does not exist"),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody, description = "A form, subject, location, field, or value is not valid"),
    )
)]
pub async fn preview(
    State(state): State<AppState>,
    Json(change): Json<BulkChange>,
) -> Result<Json<Vec<ValueChange>>, ApiError> {
    let intake = &state.intake;
    Ok(Json(
        bulk::preview(&intake.pool, &intake.config, &change).await?,
    ))
}

/// Sets each value that the preview lists and records the change, with every changed row's
/// previous values, as the one that undo reverts.
#[utoipa::path(
    post,
    operation_id = "applyBulkChange",
    path = "/api/bulk/apply",
    tag = "catalogue",
    request_body = BulkChange,
    responses(
        (status = OK, body = Vec<ValueChange>),
        (status = NOT_FOUND, body = ErrorBody, description = "A selected work does not exist"),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody, description = "A form, subject, location, field, or value is not valid"),
    )
)]
pub async fn apply(
    State(state): State<AppState>,
    Json(change): Json<BulkChange>,
) -> Result<Json<Vec<ValueChange>>, ApiError> {
    let intake = &state.intake;
    Ok(Json(
        bulk::apply(&intake.pool, &intake.config, &change).await?,
    ))
}

/// Restores the values that the last applied bulk change replaced, and forgets the change.
#[utoipa::path(
    post,
    operation_id = "undoBulkChange",
    path = "/api/bulk/undo",
    tag = "catalogue",
    responses(
        (status = OK, body = Undone),
        (status = NOT_FOUND, body = ErrorBody, description = "No bulk change is recorded"),
        (status = CONFLICT, body = ErrorBody, description = "A row that the change set has changed since; nothing is restored"),
    )
)]
pub async fn undo(State(state): State<AppState>) -> Result<Json<Undone>, ApiError> {
    let rows = bulk::undo(&state.intake.pool).await?;
    Ok(Json(Undone { rows }))
}

/// Returns the last applied bulk change, which undo reverts.
#[utoipa::path(
    get,
    operation_id = "getLastBulkChange",
    path = "/api/bulk/last",
    tag = "catalogue",
    responses(
        (status = OK, body = LastBulkChange),
        (status = NOT_FOUND, body = ErrorBody, description = "No bulk change is recorded"),
    )
)]
pub async fn last(State(state): State<AppState>) -> Result<Json<LastBulkChange>, ApiError> {
    bulk::last(&state.intake.pool)
        .await?
        .map(Json)
        .ok_or_else(|| ApiError::not_found("a bulk change"))
}
