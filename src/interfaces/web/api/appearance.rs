use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};

use crate::appearance::{self, AppearanceError, AppearanceView, SelectionChange};
use crate::core::theme::Theme;
use crate::formats::digest;
use crate::interfaces::web::AppState;
use crate::interfaces::web::error::{ApiError, ErrorBody};

/// Returns the theme and mode in effect and every theme, with the reason each invalid theme is
/// invalid and the keys each theme's appearance tables have that are ignored.
#[utoipa::path(
    get,
    operation_id = "getAppearance",
    path = "/api/appearance",
    tag = "settings",
    responses((status = OK, body = AppearanceView))
)]
pub async fn get(State(state): State<AppState>) -> Result<Json<AppearanceView>, ApiError> {
    let config = state.intake.config.appearance.clone();
    let view = blocking(move || appearance::view(&config)).await?;
    Ok(Json(view))
}

/// Stores the theme and mode that the body gives in the selection, keeping the other values.
#[utoipa::path(
    put,
    operation_id = "setAppearance",
    path = "/api/appearance",
    tag = "settings",
    request_body = SelectionChange,
    responses(
        (status = OK, body = AppearanceView),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody, description = "No valid theme has the id"),
    )
)]
pub async fn set(
    State(state): State<AppState>,
    Json(change): Json<SelectionChange>,
) -> Result<Json<AppearanceView>, ApiError> {
    let config = state.intake.config.appearance.clone();
    let view = blocking(move || {
        appearance::select(&config, &change)?;
        appearance::view(&config)
    })
    .await?;
    Ok(Json(view))
}

/// Returns the theme in effect as CSS: its style properties on `:root` and its colour tokens in
/// one block per appearance, with an `ETag` of the content, which a matching `If-None-Match`
/// answers with 304 Not Modified.
#[utoipa::path(
    get,
    operation_id = "getThemeCss",
    path = "/api/appearance/theme.css",
    tag = "settings",
    responses(
        (status = OK, body = String, content_type = "text/css"),
        (status = NOT_MODIFIED, description = "The stylesheet has the ETag that the request names"),
    )
)]
pub async fn css(State(state): State<AppState>, headers: HeaderMap) -> Result<Response, ApiError> {
    let config = state.intake.config.appearance.clone();
    let css = blocking(move || {
        let theme = appearance::current_theme(&config)?;
        Ok(theme.css(&Theme::builtin()))
    })
    .await?;
    let etag = format!("\"{}\"", digest::sha256_of(css.as_bytes()));
    let matched = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.split(',').any(|tag| tag.trim() == etag));
    let cache = [
        (header::CACHE_CONTROL, "no-cache".to_owned()),
        (header::ETAG, etag),
    ];
    if matched {
        return Ok((StatusCode::NOT_MODIFIED, cache).into_response());
    }
    Ok((
        cache,
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        css,
    )
        .into_response())
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, AppearanceError> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &error))?
        .map_err(|error| match error {
            AppearanceError::UnknownTheme { .. } | AppearanceError::InvalidTheme { .. } => {
                ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, &error)
            }
            error => ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &error),
        })
}
