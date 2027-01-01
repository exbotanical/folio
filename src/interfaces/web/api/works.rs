use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use serde::Serialize;
use sqlx::SqliteConnection;
use utoipa::ToSchema;

use super::page::{ListQuery, PageView};
use super::rules::{check_form, check_roles, deletion};
use crate::core::model::work::{Work, WorkId};
use crate::interfaces::web::AppState;
use crate::interfaces::web::error::{ApiError, ErrorBody};
use crate::store::{self, works};

/// A stored work.
#[derive(Debug, Serialize, ToSchema)]
pub struct WorkView {
    pub id: WorkId,
    #[serde(flatten)]
    pub work: Work,
}

/// Lists the works in order of preferred title.
#[utoipa::path(
    get,
    path = "/api/works",
    tag = "catalogue",
    params(ListQuery),
    responses((status = OK, body = PageView<WorkView>))
)]
pub async fn list(
    State(state): State<AppState>,
    Query(query): Query<ListQuery>,
) -> Result<Json<PageView<WorkView>>, ApiError> {
    let page = works::list(
        &state.intake.pool,
        query.query(),
        query.offset(),
        query.limit(),
    )
    .await?;
    Ok(Json(PageView::of(page, |(id, work)| WorkView { id, work })))
}

#[utoipa::path(
    get,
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

/// Stores a work. Its contributions have work roles and its form is a configured one.
#[utoipa::path(
    post,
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

/// Replaces a work's values, titles, contributions, and relations.
#[utoipa::path(
    put,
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

/// Deletes a work that has no editions and that no other work relates to.
#[utoipa::path(
    delete,
    path = "/api/works/{id}",
    tag = "catalogue",
    params(("id" = i64, Path, description = "The work's id")),
    responses(
        (status = NO_CONTENT),
        (status = NOT_FOUND, body = ErrorBody),
        (status = CONFLICT, body = ErrorBody, description = "The work has editions or another work relates to it"),
    )
)]
pub async fn delete(
    State(state): State<AppState>,
    Path(id): Path<WorkId>,
) -> Result<StatusCode, ApiError> {
    let mut conn = store::acquire(&state.intake.pool).await?;
    works::delete(&mut conn, id).await.map_err(deletion)?;
    Ok(StatusCode::NO_CONTENT)
}

fn check(state: &AppState, work: &Work) -> Result<(), ApiError> {
    check_roles(&work.contributions, true)?;
    check_form(
        &state.intake.config,
        work.form.as_ref().map(|form| form.key.as_str()),
    )
}

async fn view(conn: &mut SqliteConnection, id: WorkId) -> Result<WorkView, ApiError> {
    let work = works::get(conn, id)
        .await?
        .ok_or_else(|| ApiError::not_found("the work"))?;
    Ok(WorkView { id, work })
}
