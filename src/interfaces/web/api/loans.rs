use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use time::Date;
use utoipa::ToSchema;

use super::items::{ItemView, view};
use crate::core::model::item::ItemId;
use crate::core::model::loan::{Loan, LoanId, calendar_date};
use crate::interfaces::web::AppState;
use crate::interfaces::web::error::{ApiError, ErrorBody};
use crate::store::{self, items};

/// A stored loan.
#[derive(Debug, Serialize, ToSchema)]
pub struct LoanView {
    pub id: LoanId,
    #[serde(flatten)]
    pub loan: Loan,
}

/// A loan of an item to a borrower. Dates are written `YYYY-MM-DD`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct LendRequest {
    pub borrower: String,
    #[serde(with = "calendar_date")]
    #[schema(value_type = String, format = Date)]
    pub loaned_at: Date,
    #[serde(default, with = "calendar_date::option")]
    #[schema(value_type = Option<String>, format = Date)]
    pub due_at: Option<Date>,
}

/// The return of a lent item.
#[derive(Debug, Deserialize, ToSchema)]
pub struct ReturnRequest {
    #[serde(with = "calendar_date")]
    #[schema(value_type = String, format = Date)]
    pub returned_at: Date,
}

/// Lends an item that is not on loan.
#[utoipa::path(
    post,
    operation_id = "lendItem",
    path = "/api/items/{item}/loans",
    tag = "catalogue",
    params(("item" = String, Path, description = "The item's ID")),
    request_body = LendRequest,
    responses(
        (status = CREATED, body = ItemView),
        (status = NOT_FOUND, body = ErrorBody),
        (status = CONFLICT, body = ErrorBody, description = "The item is on loan"),
    )
)]
pub async fn lend(
    State(state): State<AppState>,
    Path(item): Path<ItemId>,
    Json(request): Json<LendRequest>,
) -> Result<(StatusCode, Json<ItemView>), ApiError> {
    let pool = &state.intake.pool;
    let loan = Loan {
        item: item.clone(),
        borrower: request.borrower,
        loaned_at: request.loaned_at,
        due_at: request.due_at,
        returned_at: None,
    };
    items::lend(pool, &loan)
        .await
        .map_err(|error| match error {
            store::Error::BrokenReference { .. } => ApiError::not_found("the item"),
            error => error.into(),
        })?;
    let mut conn = store::acquire(pool).await?;
    Ok((
        StatusCode::CREATED,
        Json(view(&mut conn, &state.intake.config.archive.root, &item).await?),
    ))
}

/// Closes an open loan.
#[utoipa::path(
    post,
    operation_id = "returnLoan",
    path = "/api/loans/{id}/return",
    tag = "catalogue",
    params(("id" = i64, Path, description = "The loan's id")),
    request_body = ReturnRequest,
    responses(
        (status = OK, body = LoanView),
        (status = NOT_FOUND, body = ErrorBody, description = "No open loan has the id"),
        (status = UNPROCESSABLE_ENTITY, body = ErrorBody, description = "The return date precedes the loan date"),
    )
)]
pub async fn close(
    State(state): State<AppState>,
    Path(id): Path<LoanId>,
    Json(request): Json<ReturnRequest>,
) -> Result<Json<LoanView>, ApiError> {
    let pool = &state.intake.pool;
    items::return_loan(pool, id, request.returned_at).await?;
    let loan = items::loan(pool, id)
        .await?
        .ok_or_else(|| ApiError::not_found("the loan"))?;
    Ok(Json(LoanView { id, loan }))
}
