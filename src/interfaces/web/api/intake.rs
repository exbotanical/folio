use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};

use crate::core::fields::FieldValues;
use crate::core::model::intake::{IntakeId, IntakeOrigin, IntakeStatus, StoredIntakeEntry};
use crate::core::model::work::WorkId;
use crate::core::report::report;
use crate::intake::apply::{ApplyOutcome, DuplicateChoice, apply as apply_entry};
use crate::intake::capture::{self, Capture};
use crate::intake::check::{self, CheckOutcome, EntryCheck};
use crate::intake::proposal::{Draft, Proposal};
use crate::intake::{automate, review, scan as inbox_scan};
use crate::interfaces::web::AppState;
use crate::interfaces::web::error::{ApiError, ErrorBody};
use crate::store;

/// Where an intake entry came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum EntrySource {
    Inbox,
    Capture,
}

/// An intake entry with its proposal.
#[derive(Debug, Serialize, ToSchema)]
pub struct IntakeEntryView {
    pub id: IntakeId,
    pub source: EntrySource,
    /// The path of an inbox file.
    pub path: Option<String>,
    /// The fields of a capture.
    pub capture: Option<Capture>,
    /// The stored paths of a capture's photos, relative to the capture folder.
    pub photos: Vec<String>,
    pub status: IntakeStatus,
    pub proposal: Option<Proposal>,
    /// The result of each check over the entry's files; an entry without files has none.
    pub checks: Vec<EntryCheck>,
    /// Why a check keeps the entry from being filed.
    pub blocked: Option<String>,
    /// Why the last identification failed.
    pub error: Option<String>,
    /// The work that applying the entry filed it under, while that work exists.
    pub applied_work: Option<WorkId>,
    /// Whether folio applied the entry without a person's review.
    pub applied_automatically: bool,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListQuery {
    /// Lists only the entries with this status.
    status: Option<IntakeStatus>,
}

/// What apply does with an inbox file that duplicates an archived file of its edition.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct ApplyChoice {
    #[serde(default)]
    pub duplicate: DuplicateChoice,
}

/// The entries that a scan recorded.
#[derive(Debug, Serialize, ToSchema)]
pub struct Scanned {
    pub entries: Vec<IntakeId>,
}

/// A physical copy that the manager enters by ISBN.
#[derive(Debug, Deserialize, ToSchema)]
pub struct PhysicalEntry {
    /// The ISBN, typed or read by a barcode scanner.
    pub isbn: String,
    #[serde(default)]
    #[schema(value_type = Object)]
    pub fields: FieldValues,
    #[serde(default)]
    pub notes: Option<String>,
}

/// The bytes of a photo.
#[derive(ToSchema)]
#[schema(value_type = String, format = Binary)]
pub struct PhotoBytes(Vec<u8>);

impl IntoResponse for PhotoBytes {
    fn into_response(self) -> Response {
        self.0.into_response()
    }
}

/// Lists the intake entries, oldest first.
#[utoipa::path(
    get,
    operation_id = "listIntakeEntries",
    path = "/api/intake",
    tag = "intake",
    params(ListQuery),
    responses((status = OK, body = Vec<IntakeEntryView>))
)]
pub async fn list(
    State(state): State<AppState>,
    Query(query): Query<ListQuery>,
) -> Result<Json<Vec<IntakeEntryView>>, ApiError> {
    let pool = &state.intake.pool;
    let mut views = Vec::new();
    for stored in store::intake::list(pool, query.status).await? {
        views.push(view(&state, stored).await?);
    }
    Ok(Json(views))
}

#[utoipa::path(
    get,
    operation_id = "getIntakeEntry",
    path = "/api/intake/{id}",
    tag = "intake",
    params(("id" = i64, Path, description = "The entry's id")),
    responses(
        (status = OK, body = IntakeEntryView),
        (status = NOT_FOUND, body = ErrorBody),
    )
)]
pub async fn get(
    State(state): State<AppState>,
    Path(id): Path<IntakeId>,
) -> Result<Json<IntakeEntryView>, ApiError> {
    let stored = store::intake::get(&state.intake.pool, id)
        .await?
        .ok_or_else(|| ApiError::not_found("the intake entry"))?;
    Ok(Json(view(&state, stored).await?))
}

/// Returns a photo of a capture, with the image type it was stored as.
#[utoipa::path(
    get,
    operation_id = "getIntakePhoto",
    path = "/api/intake/{id}/photos/{index}",
    tag = "intake",
    params(
        ("id" = i64, Path, description = "The entry's id"),
        ("index" = usize, Path, description = "The photo's position among the entry's photos, from 0"),
    ),
    responses(
        (status = OK, body = PhotoBytes, content_type = "image/*"),
        (status = NOT_FOUND, body = ErrorBody, description = "The entry has no photo at the index"),
    )
)]
pub async fn photo(
    State(state): State<AppState>,
    Path((id, index)): Path<(IntakeId, usize)>,
) -> Result<Response, ApiError> {
    let intake = &state.intake;
    let photos = store::intake::photos(&intake.pool, id).await?;
    let (path, content_type) = photos
        .get(index)
        .and_then(|stored| capture::photo_file(&intake.config.intake.captures, stored))
        .ok_or_else(|| ApiError::not_found("the photo"))?;
    let bytes = tokio::fs::read(&path)
        .await
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => ApiError::not_found("the photo"),
            _ => ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &error),
        })?;
    Ok(([(header::CONTENT_TYPE, content_type)], PhotoBytes(bytes)).into_response())
}

/// Records the new, settled files that the inbox patterns name as pending entries. With
/// `intake.watch` on, folio then identifies them, and files those that `intake.auto_apply`
/// files, after the response.
#[utoipa::path(
    post,
    operation_id = "scanInbox",
    path = "/api/intake/scan",
    tag = "intake",
    responses((status = OK, body = Scanned))
)]
pub async fn scan(State(state): State<AppState>) -> Result<Json<Scanned>, ApiError> {
    let intake = &state.intake;
    let entries = inbox_scan::scan_inbox(intake).await?;
    if intake.config.intake.watch {
        let intake = Arc::clone(intake);
        let created = entries.clone();
        tokio::spawn(async move { automate::identify_new(&intake, &created).await });
    }
    Ok(Json(Scanned { entries }))
}

/// Records a physical copy by ISBN and identifies it.
#[utoipa::path(
    post,
    operation_id = "addPhysicalEntry",
    path = "/api/intake/physical",
    tag = "intake",
    request_body = PhysicalEntry,
    responses(
        (status = CREATED, body = IntakeEntryView),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody, description = "The ISBN is not valid"),
    )
)]
pub async fn physical(
    State(state): State<AppState>,
    Json(entry): Json<PhysicalEntry>,
) -> Result<(StatusCode, Json<IntakeEntryView>), ApiError> {
    let stored = capture::physical(&state.intake, &entry.isbn, entry.fields, entry.notes).await?;
    Ok((StatusCode::CREATED, Json(view(&state, stored).await?)))
}

/// Looks the entry up in the sources and stores a proposal with ranked candidates. With
/// `intake.auto_apply` on, an entry that identification marks identified is then filed; a
/// failed apply leaves it identified.
#[utoipa::path(
    post,
    operation_id = "identifyIntakeEntry",
    path = "/api/intake/{id}/identify",
    tag = "intake",
    params(("id" = i64, Path, description = "The entry's id")),
    responses(
        (status = OK, body = IntakeEntryView),
        (status = NOT_FOUND, body = ErrorBody),
        (status = CONFLICT, body = ErrorBody, description = "The entry is applied or rejected"),
    )
)]
pub async fn identify(
    State(state): State<AppState>,
    Path(id): Path<IntakeId>,
) -> Result<Json<IntakeEntryView>, ApiError> {
    let intake = &state.intake;
    let mut stored = review::identify(intake, id).await?;
    match automate::file_confident(intake, id).await {
        Ok(None) => {}
        Ok(Some(_)) => {
            stored = store::intake::get(&intake.pool, id)
                .await?
                .ok_or_else(|| ApiError::not_found("the intake entry"))?;
        }
        // The entry stays identified, and its apply reports the failure again.
        Err(error) => {
            let error = report(&error);
            tracing::warn!(entry = id.0, %error, "the automatic apply of an entry failed");
        }
    }
    Ok(Json(view(&state, stored).await?))
}

/// Replaces the draft of the entry's proposal.
#[utoipa::path(
    put,
    operation_id = "updateIntakeDraft",
    path = "/api/intake/{id}/draft",
    tag = "intake",
    params(("id" = i64, Path, description = "The entry's id")),
    request_body = Draft,
    responses(
        (status = OK, body = IntakeEntryView),
        (status = NOT_FOUND, body = ErrorBody),
        (status = CONFLICT, body = ErrorBody, description = "The entry is applied or rejected"),
    )
)]
pub async fn edit(
    State(state): State<AppState>,
    Path(id): Path<IntakeId>,
    Json(draft): Json<Draft>,
) -> Result<Json<IntakeEntryView>, ApiError> {
    let stored = review::edit(&state.intake, id, draft).await?;
    Ok(Json(view(&state, stored).await?))
}

/// Files the entry's draft in the catalogue and, for an inbox file, in the archive, once its
/// checks pass. An inbox file identical to an archived file is closed as its duplicate; for one
/// of the same edition, part, and format as an archived file, the choice skips it (the default),
/// replaces the archived file, or keeps both.
#[utoipa::path(
    post,
    operation_id = "applyIntakeEntry",
    path = "/api/intake/{id}/apply",
    tag = "intake",
    params(("id" = i64, Path, description = "The entry's id")),
    request_body(content = ApplyChoice, description = "The choice for a duplicate; without a body, a duplicate is skipped"),
    responses(
        (status = OK, body = ApplyOutcome),
        (status = NOT_FOUND, body = ErrorBody),
        (status = CONFLICT, body = ErrorBody, description = "The entry is not identified or reviewed, a check blocks it, or the file name is taken"),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody, description = "The draft cannot be filed"),
    )
)]
pub async fn apply(
    State(state): State<AppState>,
    Path(id): Path<IntakeId>,
    choice: Option<Json<ApplyChoice>>,
) -> Result<Json<ApplyOutcome>, ApiError> {
    let choice = choice.map_or_default(|Json(choice)| choice);
    Ok(Json(
        apply_entry(&state.intake, id, choice.duplicate).await?,
    ))
}

/// Moves the files of an open entry in which a check found something to the Trash, the inbox
/// file or the capture's photos, and rejects the entry.
#[utoipa::path(
    post,
    operation_id = "trashIntakeEntry",
    path = "/api/intake/{id}/trash",
    tag = "intake",
    params(("id" = i64, Path, description = "The entry's id")),
    responses(
        (status = OK, body = IntakeEntryView),
        (status = NOT_FOUND, body = ErrorBody),
        (status = CONFLICT, body = ErrorBody, description = "The entry is applied or rejected, or no check found anything in it"),
        (status = INTERNAL_SERVER_ERROR, body = ErrorBody, description = "A file was not moved to the Trash"),
    )
)]
pub async fn trash(
    State(state): State<AppState>,
    Path(id): Path<IntakeId>,
) -> Result<Json<IntakeEntryView>, ApiError> {
    let stored = review::discard(&state.intake, id).await?;
    Ok(Json(view(&state, stored).await?))
}

/// Rejects the entry, leaving its file or photos in place.
#[utoipa::path(
    post,
    operation_id = "rejectIntakeEntry",
    path = "/api/intake/{id}/reject",
    tag = "intake",
    params(("id" = i64, Path, description = "The entry's id")),
    responses(
        (status = OK, body = IntakeEntryView),
        (status = NOT_FOUND, body = ErrorBody),
        (status = CONFLICT, body = ErrorBody, description = "The entry is applied"),
    )
)]
pub async fn reject(
    State(state): State<AppState>,
    Path(id): Path<IntakeId>,
) -> Result<Json<IntakeEntryView>, ApiError> {
    let stored = review::reject(&state.intake, id).await?;
    Ok(Json(view(&state, stored).await?))
}

async fn view(state: &AppState, stored: StoredIntakeEntry) -> Result<IntakeEntryView, ApiError> {
    let checks = check::status(&state.intake, &stored).await?;
    // A file without a result is checked when the entry is identified or applied.
    let settled: Vec<EntryCheck> = checks
        .iter()
        .filter(|check| check.outcome != CheckOutcome::Unchecked)
        .cloned()
        .collect();
    let blocked = check::blocking(&settled);
    let decode_error =
        |error: serde_json::Error| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &error);
    let (source, path, capture) = match stored.entry.origin {
        IntakeOrigin::Inbox { path, .. } => (EntrySource::Inbox, Some(path), None),
        IntakeOrigin::Capture { payload, .. } => (
            EntrySource::Capture,
            None,
            Some(serde_json::from_value(payload).map_err(decode_error)?),
        ),
    };
    let proposal = stored
        .entry
        .proposal
        .map(serde_json::from_value)
        .transpose()
        .map_err(decode_error)?;
    Ok(IntakeEntryView {
        id: stored.id,
        source,
        path,
        capture,
        photos: store::intake::photos(&state.intake.pool, stored.id).await?,
        status: stored.entry.status,
        proposal,
        checks,
        blocked,
        error: stored.entry.error,
        applied_work: stored.applied_work,
        applied_automatically: stored.applied_automatically,
        created_at: stored.created_at,
        updated_at: stored.updated_at,
    })
}
