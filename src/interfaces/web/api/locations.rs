use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::Serialize;
use utoipa::ToSchema;

use super::rules::deletion;
use crate::core::model::location::{Location, LocationId};
use crate::interfaces::web::AppState;
use crate::interfaces::web::error::{ApiError, ErrorBody};
use crate::store::items;

/// A stored location.
#[derive(Debug, Serialize, ToSchema)]
pub struct LocationView {
    pub id: LocationId,
    #[serde(flatten)]
    pub location: Location,
}

/// Lists the location tree, each parent before its children.
#[utoipa::path(
    get,
    operation_id = "listLocations",
    path = "/api/locations",
    tag = "catalogue",
    responses((status = OK, body = Vec<LocationView>))
)]
pub async fn list(State(state): State<AppState>) -> Result<Json<Vec<LocationView>>, ApiError> {
    let locations = items::locations(&state.intake.pool).await?;
    Ok(Json(
        locations
            .into_iter()
            .map(|(id, location)| LocationView { id, location })
            .collect(),
    ))
}

#[utoipa::path(
    get,
    operation_id = "getLocation",
    path = "/api/locations/{id}",
    tag = "catalogue",
    params(("id" = i64, Path, description = "The location's id")),
    responses(
        (status = OK, body = LocationView),
        (status = NOT_FOUND, body = ErrorBody),
    )
)]
pub async fn get(
    State(state): State<AppState>,
    Path(id): Path<LocationId>,
) -> Result<Json<LocationView>, ApiError> {
    let location = items::location(&state.intake.pool, id)
        .await?
        .ok_or_else(|| ApiError::not_found("the location"))?;
    Ok(Json(LocationView { id, location }))
}

/// Stores a location under its parent, or at the top of the tree.
#[utoipa::path(
    post,
    operation_id = "createLocation",
    path = "/api/locations",
    tag = "catalogue",
    request_body = Location,
    responses(
        (status = CREATED, body = LocationView),
        (status = CONFLICT, body = ErrorBody, description = "The parent has a location of the name"),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody, description = "The parent does not exist"),
    )
)]
pub async fn create(
    State(state): State<AppState>,
    Json(location): Json<Location>,
) -> Result<(StatusCode, Json<LocationView>), ApiError> {
    let id = items::create_location(&state.intake.pool, &location).await?;
    Ok((StatusCode::CREATED, Json(LocationView { id, location })))
}

/// Renames a location or moves it under another parent.
#[utoipa::path(
    put,
    operation_id = "updateLocation",
    path = "/api/locations/{id}",
    tag = "catalogue",
    params(("id" = i64, Path, description = "The location's id")),
    request_body = Location,
    responses(
        (status = OK, body = LocationView),
        (status = NOT_FOUND, body = ErrorBody),
        (status = CONFLICT, body = ErrorBody, description = "The parent has a location of the name"),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody, description = "The parent does not exist, or is the location or one of its descendants"),
    )
)]
pub async fn update(
    State(state): State<AppState>,
    Path(id): Path<LocationId>,
    Json(location): Json<Location>,
) -> Result<Json<LocationView>, ApiError> {
    items::update_location(&state.intake.pool, id, &location).await?;
    Ok(Json(LocationView { id, location }))
}

/// Deletes a location that holds no items and no other locations.
#[utoipa::path(
    delete,
    operation_id = "deleteLocation",
    path = "/api/locations/{id}",
    tag = "catalogue",
    params(("id" = i64, Path, description = "The location's id")),
    responses(
        (status = NO_CONTENT),
        (status = NOT_FOUND, body = ErrorBody),
        (status = CONFLICT, body = ErrorBody, description = "The location holds items or locations"),
    )
)]
pub async fn delete(
    State(state): State<AppState>,
    Path(id): Path<LocationId>,
) -> Result<StatusCode, ApiError> {
    items::delete_location(&state.intake.pool, id)
        .await
        .map_err(deletion)?;
    Ok(StatusCode::NO_CONTENT)
}
