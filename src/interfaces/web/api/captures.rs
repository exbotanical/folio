use std::sync::Arc;

use axum::Json;
use axum::extract::{Multipart, Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use super::editions::CoverBytes;
use crate::core::fields::{AppliesTo, FieldEntry};
use crate::core::model::edition::EditionId;
use crate::core::report::report;
use crate::intake::capture::{self, Capture, CaptureAck, Photo};
use crate::intake::review;
use crate::intake::summary::{IsbnSummary, summarize};
use crate::interfaces::web::AppState;
use crate::interfaces::web::error::{ApiError, ErrorBody};
use crate::sources::covers;
use crate::store;

/// The largest capture upload: a handful of phone photos at full resolution.
pub const BODY_LIMIT: usize = 64 * 1024 * 1024;

/// The most editions that one owned-list response carries.
const OWNED_PAGE: u32 = 500;

/// The parts of a capture upload: one `capture` part and any number of `photo` parts.
#[derive(ToSchema)]
pub struct CaptureUpload {
    /// The capture's fields as JSON.
    capture: Capture,
    /// The photos, each with its image type.
    #[schema(value_type = Vec<String>, format = Binary)]
    photo: Vec<Photo>,
}

impl CaptureUpload {
    /// Reads the parts of the upload, ignoring parts of other names.
    async fn read(mut multipart: Multipart) -> Result<Self, ApiError> {
        let mut capture = None;
        let mut photo = Vec::new();
        while let Some(field) = multipart.next_field().await? {
            match field.name() {
                Some("capture") => {
                    let text = field.text().await?;
                    let parsed = serde_json::from_str(&text)
                        .map_err(|error| ApiError::new(StatusCode::BAD_REQUEST, &error))?;
                    capture = Some(parsed);
                }
                Some("photo") => {
                    let content_type = field.content_type().unwrap_or_default().to_owned();
                    let bytes = field.bytes().await?.to_vec();
                    photo.push(Photo {
                        content_type,
                        bytes,
                    });
                }
                _ => {}
            }
        }
        let capture =
            capture.ok_or_else(|| ApiError::bad_request("the upload has no capture part"))?;
        Ok(Self { capture, photo })
    }
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct OwnedQuery {
    /// The cursor of the previous response; 0 or absent lists from the start.
    #[serde(default)]
    since: i64,
}

/// The owned editions that changed after a cursor.
#[derive(Debug, Serialize, ToSchema)]
pub struct OwnedPage {
    pub entries: Vec<OwnedEntry>,
    /// The cursor for the next request, which lists what changes after this response.
    pub cursor: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OwnedEntry {
    pub edition: EditionId,
    pub title: String,
    pub isbns: Vec<String>,
}

/// Records a capture from the phone app and starts its identification, which the response
/// does not wait for. An upload whose UUID is already stored returns the same acknowledgement,
/// records nothing, and retries the identification of a capture that is still pending.
#[utoipa::path(
    post,
    operation_id = "createCapture",
    path = "/api/captures",
    tag = "captures",
    request_body(content = CaptureUpload, content_type = "multipart/form-data"),
    responses(
        (status = OK, body = CaptureAck),
        (status = BAD_REQUEST, body = ErrorBody, description = "The upload has no valid capture part"),
        (status = UNSUPPORTED_MEDIA_TYPE, body = ErrorBody, description = "A photo is not an accepted image type"),
    )
)]
pub async fn create(
    State(state): State<AppState>,
    multipart: Multipart,
) -> Result<Json<CaptureAck>, ApiError> {
    let upload = CaptureUpload::read(multipart).await?;
    let ack = capture::record(&state.intake, &upload.capture, upload.photo).await?;
    let intake = Arc::clone(&state.intake);
    tokio::spawn(async move {
        if let Err(error) = review::identify_pending(&intake, ack.entry).await {
            let error = report(&error);
            tracing::warn!(entry = ack.entry.0, %error, "identifying a capture failed");
        }
    });
    Ok(Json(ack))
}

/// Lists the ISBNs and titles of the owned editions whose copies changed after the cursor.
#[utoipa::path(
    get,
    operation_id = "listOwned",
    path = "/api/owned",
    tag = "captures",
    params(OwnedQuery),
    responses((status = OK, body = OwnedPage))
)]
pub async fn owned(
    State(state): State<AppState>,
    Query(query): Query<OwnedQuery>,
) -> Result<Json<OwnedPage>, ApiError> {
    let owned = store::items::owned(&state.intake.pool, query.since, OWNED_PAGE).await?;
    let cursor = owned.last().map_or(query.since, |entry| entry.cursor);
    Ok(Json(OwnedPage {
        entries: owned
            .into_iter()
            .map(|entry| OwnedEntry {
                edition: entry.edition,
                title: entry.title,
                isbns: entry.isbns,
            })
            .collect(),
        cursor,
    }))
}

/// Looks an ISBN up in the sources and returns the top candidate's values, which fill the
/// capture form, and keeps its cover in the cover folder. Nothing in the catalogue changes.
#[utoipa::path(
    get,
    operation_id = "lookUpIsbn",
    path = "/api/isbn/{isbn}",
    tag = "captures",
    params(("isbn" = String, Path, description = "The ISBN-10 or ISBN-13, with or without hyphens")),
    responses(
        (status = OK, body = IsbnSummary),
        (status = NOT_FOUND, body = ErrorBody, description = "No source knows the ISBN"),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody, description = "The ISBN is not valid"),
        (status = BAD_GATEWAY, body = ErrorBody, description = "Every lookup failed"),
    )
)]
pub async fn isbn(
    State(state): State<AppState>,
    Path(isbn): Path<String>,
) -> Result<Json<IsbnSummary>, ApiError> {
    summarize(&state.intake, &isbn)
        .await?
        .map(Json)
        .ok_or_else(|| ApiError::not_found("a record of the ISBN"))
}

/// Returns a cover that an ISBN lookup kept in the cover folder, without a fetch.
#[utoipa::path(
    get,
    operation_id = "getKeptCover",
    path = "/api/covers/{key}",
    tag = "captures",
    params(("key" = String, Path, description = "The cover's key from an ISBN summary")),
    responses(
        (status = OK, body = CoverBytes, content_type = "image/*"),
        (status = NOT_FOUND, body = ErrorBody, description = "No cover is kept under the key"),
    )
)]
pub async fn cover(
    State(state): State<AppState>,
    Path(key): Path<String>,
) -> Result<Response, ApiError> {
    let cover = covers::cached(&state.intake.config.archive.covers, &key)
        .await
        .map_err(|error| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &error))?
        .ok_or_else(|| ApiError::not_found("the cover"))?;
    Ok((
        [(header::CONTENT_TYPE, cover.content_type)],
        CoverBytes(cover.bytes),
    )
        .into_response())
}

/// Lists the enabled fields of a physical copy, which the capture form renders: those that
/// apply to every item and those that apply to physical items only.
#[utoipa::path(
    get,
    operation_id = "listCopyFields",
    path = "/api/copy-fields",
    tag = "captures",
    responses((status = OK, body = Vec<FieldEntry>))
)]
pub async fn copy_fields(State(state): State<AppState>) -> Json<Vec<FieldEntry>> {
    let entries = state.intake.config.fields.to_entries();
    Json(
        entries
            .into_iter()
            .filter(|entry| {
                entry.enabled && matches!(entry.applies_to, AppliesTo::Item | AppliesTo::Physical)
            })
            .collect(),
    )
}
