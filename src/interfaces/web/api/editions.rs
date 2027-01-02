use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use sqlx::SqliteConnection;
use utoipa::ToSchema;

use super::page::{ListQuery, PageView};
use super::rules::{check_roles, deletion};
use crate::core::model::edition::{Edition, EditionId, Part, PartId};
use crate::core::report::report;
use crate::formats::audiobook;
use crate::interfaces::web::AppState;
use crate::interfaces::web::error::{ApiError, ErrorBody};
use crate::sources::covers::image_type;
use crate::store::{self, editions, items};

/// A stored edition with its volumes or issues.
#[derive(Debug, Serialize, ToSchema)]
pub struct EditionView {
    pub id: EditionId,
    #[serde(flatten)]
    pub edition: Edition,
    /// The volumes or issues in order.
    pub parts: Vec<PartView>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartView {
    pub id: PartId,
    #[serde(flatten)]
    pub part: Part,
}

/// The bytes of a cover image.
#[derive(ToSchema)]
#[schema(value_type = String, format = Binary)]
pub struct CoverBytes(pub(super) Vec<u8>);

impl IntoResponse for CoverBytes {
    fn into_response(self) -> Response {
        self.0.into_response()
    }
}

/// Lists the editions in order of title, without the title's non-filing characters.
#[utoipa::path(
    get,
    operation_id = "listEditions",
    path = "/api/editions",
    tag = "catalogue",
    params(ListQuery),
    responses((status = OK, body = PageView<EditionView>))
)]
pub async fn list(
    State(state): State<AppState>,
    Query(query): Query<ListQuery>,
) -> Result<Json<PageView<EditionView>>, ApiError> {
    let pool = &state.intake.pool;
    let page = editions::list(pool, query.query(), query.offset(), query.limit()).await?;
    let ids: Vec<EditionId> = page.entries.iter().map(|(id, _)| *id).collect();
    let mut parts = editions::parts_of(pool, &ids).await?;
    let entries = page
        .entries
        .into_iter()
        .map(|(id, edition)| EditionView {
            id,
            edition,
            parts: part_views(parts.remove(&id).unwrap_or_default()),
        })
        .collect();
    Ok(Json(PageView {
        total: page.total,
        entries,
    }))
}

#[utoipa::path(
    get,
    operation_id = "getEdition",
    path = "/api/editions/{id}",
    tag = "catalogue",
    params(("id" = i64, Path, description = "The edition's id")),
    responses(
        (status = OK, body = EditionView),
        (status = NOT_FOUND, body = ErrorBody),
    )
)]
pub async fn get(
    State(state): State<AppState>,
    Path(id): Path<EditionId>,
) -> Result<Json<EditionView>, ApiError> {
    let mut conn = store::acquire(&state.intake.pool).await?;
    Ok(Json(view(&mut conn, id).await?))
}

/// Returns the cover that an audiobook of the edition embeds in its audio files, else the
/// edition's Open Library cover, which folio fetches once and keeps, so that the browser requests
/// no image from another site.
#[utoipa::path(
    get,
    operation_id = "getEditionCover",
    path = "/api/editions/{id}/cover",
    tag = "catalogue",
    params(("id" = i64, Path, description = "The edition's id")),
    responses(
        (status = OK, body = CoverBytes, content_type = "image/*"),
        (status = NOT_FOUND, body = ErrorBody, description = "The edition has no embedded or Open Library cover, or its fetch failed"),
    )
)]
pub async fn cover(
    State(state): State<AppState>,
    Path(id): Path<EditionId>,
) -> Result<Response, ApiError> {
    let intake = &state.intake;
    let missing = || ApiError::not_found("the cover");
    let mut conn = store::acquire(&intake.pool).await?;
    let edition = editions::get(&mut conn, id).await?.ok_or_else(missing)?;
    if let Some((bytes, content_type)) = embedded_cover(&state, &mut conn, id).await? {
        return Ok(([(header::CONTENT_TYPE, content_type)], CoverBytes(bytes)).into_response());
    }
    let url = edition.cover_url.ok_or_else(missing)?;
    let covers = intake.sources.covers.as_ref().ok_or_else(missing)?;
    let cover = covers
        .get(&intake.config.archive.covers, &url)
        .await
        .map_err(|error| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &error))?
        .ok_or_else(missing)?;
    Ok((
        [(header::CONTENT_TYPE, cover.content_type)],
        CoverBytes(cover.bytes),
    )
        .into_response())
}

/// The image that the first audiobook of the edition embeds, with its media type. An audiobook
/// whose files cannot be read has none.
async fn embedded_cover(
    state: &AppState,
    conn: &mut SqliteConnection,
    id: EditionId,
) -> Result<Option<(Vec<u8>, &'static str)>, ApiError> {
    let stored = items::of_editions(&mut *conn, &[id]).await?;
    let Some(file) = stored
        .into_iter()
        .filter_map(|item| item.file)
        .find(|file| file.format == audiobook::NAME)
    else {
        return Ok(None);
    };
    let path = state.intake.config.archive.root.join(&file.path);
    let read = tokio::task::spawn_blocking(move || audiobook::cover(&path))
        .await
        .map_err(|error| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &error))?;
    let bytes = match read {
        Ok(bytes) => bytes,
        Err(error) => {
            tracing::warn!(error = %report(&error), "the cover of an audiobook was not read");
            None
        }
    };
    Ok(bytes.and_then(|bytes| image_type(&bytes).map(|content_type| (bytes, content_type))))
}

/// Stores an edition of a work. Its contributions have every role but the work's.
#[utoipa::path(
    post,
    operation_id = "createEdition",
    path = "/api/editions",
    tag = "catalogue",
    request_body = Edition,
    responses(
        (status = CREATED, body = EditionView),
        (status = CONFLICT, body = ErrorBody, description = "An identifier repeats"),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody, description = "A role, user field, contributor, or the work is not valid"),
    )
)]
pub async fn create(
    State(state): State<AppState>,
    Json(edition): Json<Edition>,
) -> Result<(StatusCode, Json<EditionView>), ApiError> {
    check_roles(&edition.contributions, false)?;
    let intake = &state.intake;
    let mut conn = store::acquire(&intake.pool).await?;
    let id = editions::create(&mut conn, &intake.config.fields, &edition).await?;
    Ok((StatusCode::CREATED, Json(view(&mut conn, id).await?)))
}

/// Replaces an edition's values, identifiers, contributions, and classifications; its parts are
/// kept.
#[utoipa::path(
    put,
    operation_id = "updateEdition",
    path = "/api/editions/{id}",
    tag = "catalogue",
    params(("id" = i64, Path, description = "The edition's id")),
    request_body = Edition,
    responses(
        (status = OK, body = EditionView),
        (status = NOT_FOUND, body = ErrorBody),
        (status = CONFLICT, body = ErrorBody, description = "An identifier repeats"),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody, description = "A role, user field, contributor, or the work is not valid"),
    )
)]
pub async fn update(
    State(state): State<AppState>,
    Path(id): Path<EditionId>,
    Json(edition): Json<Edition>,
) -> Result<Json<EditionView>, ApiError> {
    check_roles(&edition.contributions, false)?;
    let intake = &state.intake;
    let mut conn = store::acquire(&intake.pool).await?;
    editions::update(&mut conn, &intake.config.fields, id, &edition).await?;
    Ok(Json(view(&mut conn, id).await?))
}

/// Deletes an edition that no item carries, with its parts.
#[utoipa::path(
    delete,
    operation_id = "deleteEdition",
    path = "/api/editions/{id}",
    tag = "catalogue",
    params(("id" = i64, Path, description = "The edition's id")),
    responses(
        (status = NO_CONTENT),
        (status = NOT_FOUND, body = ErrorBody),
        (status = CONFLICT, body = ErrorBody, description = "An item carries the edition"),
    )
)]
pub async fn delete(
    State(state): State<AppState>,
    Path(id): Path<EditionId>,
) -> Result<StatusCode, ApiError> {
    let mut conn = store::acquire(&state.intake.pool).await?;
    editions::delete(&mut conn, id).await.map_err(deletion)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Appends a volume or issue to an edition.
#[utoipa::path(
    post,
    operation_id = "addEditionPart",
    path = "/api/editions/{id}/parts",
    tag = "catalogue",
    params(("id" = i64, Path, description = "The edition's id")),
    request_body = Part,
    responses(
        (status = CREATED, body = EditionView),
        (status = NOT_FOUND, body = ErrorBody),
    )
)]
pub async fn add_part(
    State(state): State<AppState>,
    Path(id): Path<EditionId>,
    Json(part): Json<Part>,
) -> Result<(StatusCode, Json<EditionView>), ApiError> {
    let mut conn = store::acquire(&state.intake.pool).await?;
    editions::add_part(&mut *conn, id, &part)
        .await
        .map_err(|error| match error {
            store::Error::BrokenReference { .. } => ApiError::not_found("the edition"),
            error => error.into(),
        })?;
    Ok((StatusCode::CREATED, Json(view(&mut conn, id).await?)))
}

/// Deletes a volume or issue of an edition that no item carries.
#[utoipa::path(
    delete,
    operation_id = "removeEditionPart",
    path = "/api/editions/{id}/parts/{part}",
    tag = "catalogue",
    params(
        ("id" = i64, Path, description = "The edition's id"),
        ("part" = i64, Path, description = "The part's id"),
    ),
    responses(
        (status = NO_CONTENT),
        (status = NOT_FOUND, body = ErrorBody),
        (status = CONFLICT, body = ErrorBody, description = "An item carries the part"),
    )
)]
pub async fn remove_part(
    State(state): State<AppState>,
    Path((id, part)): Path<(EditionId, PartId)>,
) -> Result<StatusCode, ApiError> {
    let pool = &state.intake.pool;
    let stored = parts(&mut *store::acquire(pool).await?, id).await?;
    if !stored.iter().any(|view| view.id == part) {
        return Err(ApiError::not_found("the part"));
    }
    editions::remove_part(pool, part).await.map_err(deletion)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn view(conn: &mut SqliteConnection, id: EditionId) -> Result<EditionView, ApiError> {
    let edition = editions::get(&mut *conn, id)
        .await?
        .ok_or_else(|| ApiError::not_found("the edition"))?;
    Ok(EditionView {
        id,
        edition,
        parts: parts(conn, id).await?,
    })
}

async fn parts(conn: &mut SqliteConnection, id: EditionId) -> Result<Vec<PartView>, ApiError> {
    Ok(part_views(editions::parts(conn, id).await?))
}

fn part_views(stored: Vec<(PartId, Part)>) -> Vec<PartView> {
    stored
        .into_iter()
        .map(|(id, part)| PartView { id, part })
        .collect()
}
