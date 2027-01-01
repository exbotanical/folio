use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use serde::Serialize;
use sqlx::SqliteConnection;
use utoipa::ToSchema;

use super::page::{ListQuery, PageView};
use super::rules::deletion;
use crate::core::model::agent::{Agent, AgentId};
use crate::interfaces::web::AppState;
use crate::interfaces::web::error::{ApiError, ErrorBody};
use crate::store::{self, agents};

/// A stored agent with the agents that are other identities of the same person.
#[derive(Debug, Serialize, ToSchema)]
pub struct AgentView {
    pub id: AgentId,
    #[serde(flatten)]
    pub agent: Agent,
    /// The linked identities, such as the legal name of a pseudonym, in order of id.
    pub links: Vec<AgentId>,
}

/// Lists the agents in order of sort name. A query lists the contributors of the works whose
/// contributors' names it matches.
#[utoipa::path(
    get,
    operation_id = "listAgents",
    path = "/api/agents",
    tag = "catalogue",
    params(ListQuery),
    responses((status = OK, body = PageView<AgentView>))
)]
pub async fn list(
    State(state): State<AppState>,
    Query(query): Query<ListQuery>,
) -> Result<Json<PageView<AgentView>>, ApiError> {
    let pool = &state.intake.pool;
    let page = agents::list(pool, query.query(), query.offset(), query.limit()).await?;
    let ids: Vec<AgentId> = page.entries.iter().map(|(id, _)| *id).collect();
    let mut links = agents::linked_to(pool, &ids).await?;
    let entries = page
        .entries
        .into_iter()
        .map(|(id, agent)| AgentView {
            id,
            agent,
            links: links.remove(&id).unwrap_or_default(),
        })
        .collect();
    Ok(Json(PageView {
        total: page.total,
        entries,
    }))
}

#[utoipa::path(
    get,
    operation_id = "getAgent",
    path = "/api/agents/{id}",
    tag = "catalogue",
    params(("id" = i64, Path, description = "The agent's id")),
    responses(
        (status = OK, body = AgentView),
        (status = NOT_FOUND, body = ErrorBody),
    )
)]
pub async fn get(
    State(state): State<AppState>,
    Path(id): Path<AgentId>,
) -> Result<Json<AgentView>, ApiError> {
    let mut conn = store::acquire(&state.intake.pool).await?;
    Ok(Json(view(&mut conn, id).await?))
}

/// Stores an agent with its aliases.
#[utoipa::path(
    post,
    operation_id = "createAgent",
    path = "/api/agents",
    tag = "catalogue",
    request_body = Agent,
    responses(
        (status = CREATED, body = AgentView),
        (status = CONFLICT, body = ErrorBody, description = "Another agent has the LC URI or Wikidata ID, or an alias repeats"),
    )
)]
pub async fn create(
    State(state): State<AppState>,
    Json(agent): Json<Agent>,
) -> Result<(StatusCode, Json<AgentView>), ApiError> {
    let mut conn = store::acquire(&state.intake.pool).await?;
    let id = agents::create(&mut conn, &agent).await?;
    Ok((StatusCode::CREATED, Json(view(&mut conn, id).await?)))
}

/// Replaces an agent's names, identifiers, and aliases.
#[utoipa::path(
    put,
    operation_id = "updateAgent",
    path = "/api/agents/{id}",
    tag = "catalogue",
    params(("id" = i64, Path, description = "The agent's id")),
    request_body = Agent,
    responses(
        (status = OK, body = AgentView),
        (status = NOT_FOUND, body = ErrorBody),
        (status = CONFLICT, body = ErrorBody, description = "Another agent has the LC URI or Wikidata ID, or an alias repeats"),
    )
)]
pub async fn update(
    State(state): State<AppState>,
    Path(id): Path<AgentId>,
    Json(agent): Json<Agent>,
) -> Result<Json<AgentView>, ApiError> {
    let mut conn = store::acquire(&state.intake.pool).await?;
    agents::update(&mut conn, id, &agent).await?;
    Ok(Json(view(&mut conn, id).await?))
}

/// Deletes an agent that no work or edition names, with its aliases and links.
#[utoipa::path(
    delete,
    operation_id = "deleteAgent",
    path = "/api/agents/{id}",
    tag = "catalogue",
    params(("id" = i64, Path, description = "The agent's id")),
    responses(
        (status = NO_CONTENT),
        (status = NOT_FOUND, body = ErrorBody),
        (status = CONFLICT, body = ErrorBody, description = "A work or edition names the agent"),
    )
)]
pub async fn delete(
    State(state): State<AppState>,
    Path(id): Path<AgentId>,
) -> Result<StatusCode, ApiError> {
    let mut conn = store::acquire(&state.intake.pool).await?;
    agents::delete(&mut conn, id).await.map_err(deletion)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Records that two agents are identities of one person.
#[utoipa::path(
    put,
    operation_id = "linkAgents",
    path = "/api/agents/{id}/links/{other}",
    tag = "catalogue",
    params(
        ("id" = i64, Path, description = "The agent's id"),
        ("other" = i64, Path, description = "The linked agent's id"),
    ),
    responses(
        (status = OK, body = AgentView),
        (status = NOT_FOUND, body = ErrorBody, description = "Either agent does not exist"),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody, description = "The agents are the same"),
    )
)]
pub async fn link(
    State(state): State<AppState>,
    Path((id, other)): Path<(AgentId, AgentId)>,
) -> Result<Json<AgentView>, ApiError> {
    let pool = &state.intake.pool;
    agents::link(pool, id, other)
        .await
        .map_err(|error| match error {
            store::Error::BrokenReference { .. } => ApiError::not_found("the agent"),
            error => error.into(),
        })?;
    let mut conn = store::acquire(pool).await?;
    Ok(Json(view(&mut conn, id).await?))
}

/// Removes the link between two agents.
#[utoipa::path(
    delete,
    operation_id = "unlinkAgents",
    path = "/api/agents/{id}/links/{other}",
    tag = "catalogue",
    params(
        ("id" = i64, Path, description = "The agent's id"),
        ("other" = i64, Path, description = "The linked agent's id"),
    ),
    responses(
        (status = OK, body = AgentView),
        (status = NOT_FOUND, body = ErrorBody),
    )
)]
pub async fn unlink(
    State(state): State<AppState>,
    Path((id, other)): Path<(AgentId, AgentId)>,
) -> Result<Json<AgentView>, ApiError> {
    let pool = &state.intake.pool;
    agents::unlink(pool, id, other).await?;
    let mut conn = store::acquire(pool).await?;
    Ok(Json(view(&mut conn, id).await?))
}

async fn view(conn: &mut SqliteConnection, id: AgentId) -> Result<AgentView, ApiError> {
    let agent = agents::get(&mut *conn, id)
        .await?
        .ok_or_else(|| ApiError::not_found("the agent"))?;
    let links = agents::linked(conn, id).await?;
    Ok(AgentView { id, agent, links })
}
