use axum::Json;
use axum::extract::{Path, State};
use serde::Serialize;
use utoipa::ToSchema;

use crate::core::model::item::ItemId;
use crate::interfaces::web::AppState;
use crate::interfaces::web::error::{ApiError, ErrorBody};
use crate::store;

/// A sync account's latest position in an item's file.
#[derive(Debug, Serialize, ToSchema)]
pub struct ReadingProgress {
    pub username: String,
    /// `KOReader`'s position string.
    pub progress: String,
    pub percentage: f64,
    pub device: String,
    /// Seconds since the Unix epoch.
    pub timestamp: i64,
}

/// Lists each sync account's latest position in the item's file, matched by the file's
/// `KOReader` partial MD5.
#[utoipa::path(
    get,
    path = "/api/items/{item}/progress",
    tag = "catalogue",
    params(("item" = String, Path, description = "The item's ID")),
    responses(
        (status = OK, body = Vec<ReadingProgress>),
        (status = NOT_FOUND, body = ErrorBody, description = "No file item has the ID"),
    )
)]
pub async fn progress(
    State(state): State<AppState>,
    Path(item): Path<String>,
) -> Result<Json<Vec<ReadingProgress>>, ApiError> {
    let pool = &state.intake.pool;
    let file = store::items::get(&mut *store::acquire(pool).await?, &ItemId(item))
        .await?
        .and_then(|stored| stored.file)
        .ok_or_else(|| ApiError::not_found("the file item"))?;
    let positions = store::kosync::progress_of_document(pool, &file.partial_md5).await?;
    Ok(Json(
        positions
            .into_iter()
            .map(|(username, position)| ReadingProgress {
                username,
                progress: position.progress,
                percentage: position.percentage,
                device: position.device,
                timestamp: position.timestamp,
            })
            .collect(),
    ))
}
