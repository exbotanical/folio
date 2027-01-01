use axum::Json;
use axum::extract::{Query, State};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::core::model::work::{WorkId, WorkType};
use crate::interfaces::web::AppState;
use crate::interfaces::web::error::ApiError;
use crate::store;

const DEFAULT_LIMIT: u32 = 50;
const MAX_LIMIT: u32 = 200;

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SearchQuery {
    /// The words to find, each as the prefix of a word in a title or a contributor's name.
    q: String,
    /// The most works to return, at most 200; 50 when absent.
    limit: Option<u32>,
}

/// A work that a search found.
#[derive(Debug, Serialize, ToSchema)]
pub struct SearchHit {
    pub work: WorkId,
    pub preferred_title: String,
    pub work_type: WorkType,
    pub first_published: Option<String>,
    pub form: Option<String>,
}

/// Finds works by their titles, their editions' titles, and their contributors' names.
#[utoipa::path(
    get,
    operation_id = "searchWorks",
    path = "/api/search",
    tag = "catalogue",
    params(SearchQuery),
    responses((status = OK, body = Vec<SearchHit>))
)]
pub async fn search(
    State(state): State<AppState>,
    Query(query): Query<SearchQuery>,
) -> Result<Json<Vec<SearchHit>>, ApiError> {
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT).min(MAX_LIMIT);
    let found = store::search::works(&state.intake.pool, &query.q, limit).await?;
    Ok(Json(
        found
            .into_iter()
            .map(|(id, work)| SearchHit {
                work: id,
                preferred_title: work.preferred_title,
                work_type: work.work_type,
                first_published: work.first_published,
                form: work.form.map(|form| form.key),
            })
            .collect(),
    ))
}
