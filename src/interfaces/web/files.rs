//! The archive files of file items at `/files/{item}`, with the content type of their format,
//! conditional requests, and byte ranges.

use std::path::{Component, Path as FilePath};

use axum::body::Body;
use axum::extract::{Path, Request, State};
use axum::response::{IntoResponse, Response};
use tower::ServiceExt;
use tower_http::services::ServeFile;

use super::AppState;
use super::error::ApiError;
use crate::core::model::item::ItemId;
use crate::store;

pub async fn serve(
    State(state): State<AppState>,
    Path(item): Path<String>,
    request: Request,
) -> Response {
    match file_path(&state, item).await {
        Ok(path) => match ServeFile::new(path).oneshot(request).await {
            Ok(response) => response.map(Body::new),
            Err(never) => match never {},
        },
        Err(error) => error.into_response(),
    }
}

/// The path of the item's file, which the catalogue records as a name in the archive root.
async fn file_path(state: &AppState, item: String) -> Result<std::path::PathBuf, ApiError> {
    let intake = &state.intake;
    let file = store::items::get(&mut *store::acquire(&intake.pool).await?, &ItemId(item))
        .await?
        .and_then(|stored| stored.file)
        .ok_or_else(|| ApiError::not_found("the file item"))?;
    let mut components = FilePath::new(&file.path).components();
    match (components.next(), components.next()) {
        (Some(Component::Normal(name)), None) => Ok(intake.config.archive.root.join(name)),
        _ => Err(ApiError::not_found("the file item")),
    }
}
