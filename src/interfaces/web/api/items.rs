use std::path::Path as FilePath;
use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use serde::{Deserialize, Serialize};
use sqlx::{Connection, SqliteConnection};
use time::OffsetDateTime;
use utoipa::ToSchema;

use super::loans::LoanView;
use super::page::{ListQuery, PageView};
use crate::core::model::item::{Item, ItemFile, ItemId, StoredItem};
use crate::core::model::loan::{Loan, LoanId};
use crate::core::model::location::LocationId;
use crate::desktop::Launcher;
use crate::interfaces::web::AppState;
use crate::interfaces::web::error::{ApiError, ErrorBody};
use crate::interfaces::web::files::{file_path, trash};
use crate::store::{self, items};

/// A stored item with its file, its location, and its loans.
#[derive(Debug, Serialize, ToSchema)]
pub struct ItemView {
    pub id: ItemId,
    #[serde(flatten)]
    pub item: Item,
    /// The archive file of a file item.
    pub file: Option<ItemFile>,
    /// The absolute path of the archive file of a file item.
    pub absolute_path: Option<String>,
    pub location: Option<LocationId>,
    /// The loans, oldest first.
    pub loans: Vec<LoanView>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// An item's values and the location that shelves it.
#[derive(Debug, Deserialize, ToSchema)]
pub struct ItemInput {
    #[serde(flatten)]
    pub item: Item,
    #[serde(default)]
    pub location: Option<LocationId>,
}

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

/// Lists the items in the order they were stored.
#[utoipa::path(
    get,
    operation_id = "listItems",
    path = "/api/items",
    tag = "catalogue",
    params(ListQuery),
    responses((status = OK, body = PageView<ItemView>))
)]
pub async fn list(
    State(state): State<AppState>,
    Query(query): Query<ListQuery>,
) -> Result<Json<PageView<ItemView>>, ApiError> {
    let pool = &state.intake.pool;
    let page = items::list(pool, query.query(), query.offset(), query.limit()).await?;
    let ids: Vec<ItemId> = page
        .entries
        .iter()
        .map(|stored| stored.id.clone())
        .collect();
    let mut loans = items::loans_of(pool, &ids).await?;
    let entries = page
        .entries
        .into_iter()
        .map(|stored| {
            let loans = loans.remove(&stored.id).unwrap_or_default();
            view_of(&state.intake.config.archive.root, stored, loans)
        })
        .collect();
    Ok(Json(PageView {
        total: page.total,
        entries,
    }))
}

#[utoipa::path(
    get,
    operation_id = "getItem",
    path = "/api/items/{item}",
    tag = "catalogue",
    params(("item" = String, Path, description = "The item's ID")),
    responses(
        (status = OK, body = ItemView),
        (status = NOT_FOUND, body = ErrorBody),
    )
)]
pub async fn get(
    State(state): State<AppState>,
    Path(item): Path<ItemId>,
) -> Result<Json<ItemView>, ApiError> {
    let mut conn = store::acquire(&state.intake.pool).await?;
    Ok(Json(
        view(&mut conn, &state.intake.config.archive.root, &item).await?,
    ))
}

/// Stores an item of an edition under a new short ID, with the user fields of its kind.
#[utoipa::path(
    post,
    operation_id = "createItem",
    path = "/api/items",
    tag = "catalogue",
    request_body = ItemInput,
    responses(
        (status = CREATED, body = ItemView),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody, description = "A user field, the edition, the part, or the location is not valid"),
    )
)]
pub async fn create(
    State(state): State<AppState>,
    Json(input): Json<ItemInput>,
) -> Result<(StatusCode, Json<ItemView>), ApiError> {
    let intake = &state.intake;
    let mut conn = store::acquire(&intake.pool).await?;
    let mut tx = conn.begin().await.map_err(store::Error::from)?;
    let id = items::create(&mut tx, &intake.config.fields, &input.item).await?;
    if input.location.is_some() {
        items::set_location(&mut *tx, &id, input.location).await?;
    }
    tx.commit().await.map_err(store::Error::from)?;
    Ok((
        StatusCode::CREATED,
        Json(view(&mut conn, &intake.config.archive.root, &id).await?),
    ))
}

/// Replaces an item's values and its location.
#[utoipa::path(
    put,
    operation_id = "updateItem",
    path = "/api/items/{item}",
    tag = "catalogue",
    params(("item" = String, Path, description = "The item's ID")),
    request_body = ItemInput,
    responses(
        (status = OK, body = ItemView),
        (status = NOT_FOUND, body = ErrorBody),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody, description = "A user field, the edition, the part, or the location is not valid"),
    )
)]
pub async fn update(
    State(state): State<AppState>,
    Path(id): Path<ItemId>,
    Json(input): Json<ItemInput>,
) -> Result<Json<ItemView>, ApiError> {
    let intake = &state.intake;
    let mut conn = store::acquire(&intake.pool).await?;
    let mut tx = conn.begin().await.map_err(store::Error::from)?;
    items::update(&mut tx, &intake.config.fields, &id, &input.item).await?;
    items::set_location(&mut *tx, &id, input.location).await?;
    tx.commit().await.map_err(store::Error::from)?;
    Ok(Json(
        view(&mut conn, &intake.config.archive.root, &id).await?,
    ))
}

/// Deletes a file item or a physical copy with its file record, location, and loans, then moves
/// its archive file to the desktop Trash; the edition and the work stay.
#[utoipa::path(
    delete,
    operation_id = "deleteItem",
    path = "/api/items/{item}",
    tag = "catalogue",
    params(("item" = String, Path, description = "The item's ID")),
    responses(
        (status = NO_CONTENT),
        (status = NOT_FOUND, body = ErrorBody),
        (status = INTERNAL_SERVER_ERROR, body = ErrorBody, description = "The catalogue no longer has the item, and its file was not moved to the Trash"),
    )
)]
pub async fn delete(
    State(state): State<AppState>,
    Path(id): Path<ItemId>,
) -> Result<StatusCode, ApiError> {
    let mut conn = store::acquire(&state.intake.pool).await?;
    let file = items::delete(&mut conn, &id).await?;
    trash(&state, file.as_slice()).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Lists each sync account's latest position in the item's file, matched by the file's
/// `KOReader` partial MD5; an audiobook has none.
#[utoipa::path(
    get,
    operation_id = "listItemProgress",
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
    let file = items::get(&mut *store::acquire(pool).await?, &ItemId(item))
        .await?
        .and_then(|stored| stored.file)
        .ok_or_else(|| ApiError::not_found("the file item"))?;
    let Some(document) = file.partial_md5 else {
        return Ok(Json(Vec::new()));
    };
    let positions = store::kosync::progress_of_document(pool, &document).await?;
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

/// Opens the item's file in the desktop's default application on the machine that folio runs
/// on, and returns without waiting for it.
#[utoipa::path(
    post,
    operation_id = "openItem",
    path = "/api/items/{item}/open",
    tag = "catalogue",
    params(("item" = String, Path, description = "The item's ID")),
    responses(
        (status = NO_CONTENT),
        (status = NOT_FOUND, body = ErrorBody, description = "No file item has the ID, or its file is missing"),
        (status = INTERNAL_SERVER_ERROR, body = ErrorBody, description = "The opener did not start"),
    )
)]
pub async fn open(
    State(state): State<AppState>,
    Extension(launcher): Extension<Arc<dyn Launcher>>,
    Path(item): Path<String>,
) -> Result<StatusCode, ApiError> {
    let path = file_path(&state, item).await?;
    if !tokio::fs::try_exists(&path).await.unwrap_or(false) {
        return Err(ApiError::not_found("the file"));
    }
    launcher
        .open(&path)
        .map_err(|error| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &error))?;
    Ok(StatusCode::NO_CONTENT)
}

/// The view of the stored item `id`, or 404 Not Found.
pub(super) async fn view(
    conn: &mut SqliteConnection,
    root: &FilePath,
    id: &ItemId,
) -> Result<ItemView, ApiError> {
    let stored = items::get(&mut *conn, id)
        .await?
        .ok_or_else(|| ApiError::not_found("the item"))?;
    let loans = items::loans(conn, &stored.id).await?;
    Ok(view_of(root, stored, loans))
}

/// The view of a stored item, whose file's absolute path is under the archive `root`.
pub(super) fn view_of(root: &FilePath, stored: StoredItem, loans: Vec<(LoanId, Loan)>) -> ItemView {
    ItemView {
        id: stored.id,
        item: stored.item,
        absolute_path: stored
            .file
            .as_ref()
            .map(|file| root.join(&file.path).to_string_lossy().into_owned()),
        file: stored.file,
        location: stored.location,
        loans: loans
            .into_iter()
            .map(|(id, loan)| LoanView { id, loan })
            .collect(),
        created_at: stored.created_at,
        updated_at: stored.updated_at,
    }
}
