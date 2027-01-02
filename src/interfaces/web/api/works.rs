use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use sqlx::SqliteConnection;
use utoipa::ToSchema;

use super::page::{ListQuery, PageView};
use super::pages::{self, WorkPage};
use super::rules::{check_form, check_roles};
use crate::core::model::subject::WorkSubject;
use crate::core::model::work::{Work, WorkId};
use crate::intake::revise::{self, WorkRevision};
use crate::interfaces::web::AppState;
use crate::interfaces::web::error::{ApiError, ErrorBody};
use crate::interfaces::web::files::trash;
use crate::store::{self, subjects, works};

/// A stored work.
#[derive(Debug, Serialize, ToSchema)]
pub struct WorkView {
    pub id: WorkId,
    #[serde(flatten)]
    pub work: Work,
    /// The subjects in tree order, assigned by the genre rules or by hand.
    pub subjects: Vec<WorkSubject>,
}

/// The subjects that a person assigns to a work.
#[derive(Debug, Deserialize, ToSchema)]
pub struct ManualSubjects {
    /// The keys of configured subject nodes.
    pub keys: Vec<String>,
}

/// Lists the works in order of preferred title.
#[utoipa::path(
    get,
    operation_id = "listWorks",
    path = "/api/works",
    tag = "catalogue",
    params(ListQuery),
    responses((status = OK, body = PageView<WorkView>))
)]
pub async fn list(
    State(state): State<AppState>,
    Query(query): Query<ListQuery>,
) -> Result<Json<PageView<WorkView>>, ApiError> {
    let pool = &state.intake.pool;
    let page = works::list(pool, query.query(), query.offset(), query.limit()).await?;
    let ids: Vec<WorkId> = page.entries.iter().map(|(id, _)| *id).collect();
    let mut subjects = subjects::of_works(pool, &ids).await?;
    let entries = page
        .entries
        .into_iter()
        .map(|(id, work)| WorkView {
            id,
            work,
            subjects: subjects.remove(&id).unwrap_or_default(),
        })
        .collect();
    Ok(Json(PageView {
        total: page.total,
        entries,
    }))
}

#[utoipa::path(
    get,
    operation_id = "getWork",
    path = "/api/works/{id}",
    tag = "catalogue",
    params(("id" = i64, Path, description = "The work's id")),
    responses(
        (status = OK, body = WorkView),
        (status = NOT_FOUND, body = ErrorBody),
    )
)]
pub async fn get(
    State(state): State<AppState>,
    Path(id): Path<WorkId>,
) -> Result<Json<WorkView>, ApiError> {
    let mut conn = store::acquire(&state.intake.pool).await?;
    Ok(Json(view(&mut conn, id).await?))
}

/// Returns the work with its contributors' names, and each edition with its contributors, parts,
/// and items, each item with its shelf, loans, and latest `KOReader` position.
#[utoipa::path(
    get,
    operation_id = "getWorkPage",
    path = "/api/works/{id}/page",
    tag = "catalogue",
    params(("id" = i64, Path, description = "The work's id")),
    responses(
        (status = OK, body = WorkPage),
        (status = NOT_FOUND, body = ErrorBody),
    )
)]
pub async fn page(
    State(state): State<AppState>,
    Path(id): Path<WorkId>,
) -> Result<Json<WorkPage>, ApiError> {
    let mut conn = store::acquire(&state.intake.pool).await?;
    Ok(Json(
        pages::page(&mut conn, &state.intake.config.archive.root, id).await?,
    ))
}

/// Returns the work, its editions, and their items as the drafts that the review editor edits.
#[utoipa::path(
    get,
    operation_id = "getWorkRevision",
    path = "/api/works/{id}/revision",
    tag = "catalogue",
    params(("id" = i64, Path, description = "The work's id")),
    responses(
        (status = OK, body = WorkRevision),
        (status = NOT_FOUND, body = ErrorBody),
    )
)]
pub async fn revision(
    State(state): State<AppState>,
    Path(id): Path<WorkId>,
) -> Result<Json<WorkRevision>, ApiError> {
    Ok(Json(revise::read(&state.intake, id).await?))
}

/// Saves the drafts of the work, its editions, and their items, checked as apply checks a
/// draft, and sorts the work again by the genre rules.
#[utoipa::path(
    put,
    operation_id = "reviseWork",
    path = "/api/works/{id}/revision",
    tag = "catalogue",
    params(("id" = i64, Path, description = "The work's id")),
    request_body = WorkRevision,
    responses(
        (status = OK, body = WorkPage),
        (status = NOT_FOUND, body = ErrorBody),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody, description = "A draft, a user field, an edition, or an item is not valid"),
    )
)]
pub async fn save_revision(
    State(state): State<AppState>,
    Path(id): Path<WorkId>,
    Json(revision): Json<WorkRevision>,
) -> Result<Json<WorkPage>, ApiError> {
    revise::save(&state.intake, id, &revision).await?;
    let mut conn = store::acquire(&state.intake.pool).await?;
    Ok(Json(
        pages::page(&mut conn, &state.intake.config.archive.root, id).await?,
    ))
}

/// Stores a work. Its contributions have work roles and its form is a configured one.
#[utoipa::path(
    post,
    operation_id = "createWork",
    path = "/api/works",
    tag = "catalogue",
    request_body = Work,
    responses(
        (status = CREATED, body = WorkView),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody, description = "A role, form, user field, contributor, or related work is not valid"),
    )
)]
pub async fn create(
    State(state): State<AppState>,
    Json(work): Json<Work>,
) -> Result<(StatusCode, Json<WorkView>), ApiError> {
    check(&state, &work)?;
    let intake = &state.intake;
    let mut conn = store::acquire(&intake.pool).await?;
    let id = works::create(&mut conn, &intake.config.fields, &work).await?;
    Ok((StatusCode::CREATED, Json(view(&mut conn, id).await?)))
}

/// Replaces a work's values, reading status, titles, contributions, and relations.
#[utoipa::path(
    put,
    operation_id = "updateWork",
    path = "/api/works/{id}",
    tag = "catalogue",
    params(("id" = i64, Path, description = "The work's id")),
    request_body = Work,
    responses(
        (status = OK, body = WorkView),
        (status = NOT_FOUND, body = ErrorBody),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody, description = "A role, form, user field, contributor, or related work is not valid"),
    )
)]
pub async fn update(
    State(state): State<AppState>,
    Path(id): Path<WorkId>,
    Json(work): Json<Work>,
) -> Result<Json<WorkView>, ApiError> {
    check(&state, &work)?;
    let intake = &state.intake;
    let mut conn = store::acquire(&intake.pool).await?;
    works::update(&mut conn, &intake.config.fields, id, &work).await?;
    Ok(Json(view(&mut conn, id).await?))
}

/// Deletes the work with its editions, items, files, contributions, subjects, loans, and
/// reading status in one transaction, then moves its items' files to the desktop Trash. Other
/// works' relations to it go too; agents stay. A failure before the commit leaves the catalogue
/// and the files unchanged.
#[utoipa::path(
    delete,
    operation_id = "deleteWork",
    path = "/api/works/{id}",
    tag = "catalogue",
    params(("id" = i64, Path, description = "The work's id")),
    responses(
        (status = NO_CONTENT),
        (status = NOT_FOUND, body = ErrorBody),
        (status = INTERNAL_SERVER_ERROR, body = ErrorBody, description = "The catalogue no longer has the work, and a file was not moved to the Trash"),
    )
)]
pub async fn delete(
    State(state): State<AppState>,
    Path(id): Path<WorkId>,
) -> Result<StatusCode, ApiError> {
    let mut conn = store::acquire(&state.intake.pool).await?;
    let files = works::delete(&mut conn, id).await?;
    trash(&state, &files).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Replaces the subjects assigned to the work by hand, then re-evaluates the genre rules for it,
/// which assign the subjects that its classifications match.
#[utoipa::path(
    put,
    operation_id = "setWorkSubjects",
    path = "/api/works/{id}/subjects",
    tag = "catalogue",
    params(("id" = i64, Path, description = "The work's id")),
    request_body = ManualSubjects,
    responses(
        (status = OK, body = WorkView),
        (status = NOT_FOUND, body = ErrorBody),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody, description = "A key is not a configured subject"),
    )
)]
pub async fn set_subjects(
    State(state): State<AppState>,
    Path(id): Path<WorkId>,
    Json(manual): Json<ManualSubjects>,
) -> Result<Json<WorkView>, ApiError> {
    let config = &state.intake.config;
    let mut conn = store::acquire(&state.intake.pool).await?;
    view(&mut conn, id).await?;
    subjects::replace_manual_assignments(&mut conn, id, &manual.keys).await?;
    subjects::apply_rules(&mut conn, &config.genres, &config.forms, id).await?;
    Ok(Json(view(&mut conn, id).await?))
}

fn check(state: &AppState, work: &Work) -> Result<(), ApiError> {
    check_roles(&work.contributions, true)?;
    check_form(
        &state.intake.config,
        work.form.as_ref().map(|form| form.key.as_str()),
    )
}

pub(super) async fn view(conn: &mut SqliteConnection, id: WorkId) -> Result<WorkView, ApiError> {
    let work = works::get(&mut *conn, id)
        .await?
        .ok_or_else(|| ApiError::not_found("the work"))?;
    let subjects = subjects::of_work(&mut *conn, id).await?;
    Ok(WorkView { id, work, subjects })
}
