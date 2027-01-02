use axum::Json;
use axum::extract::multipart::MultipartError;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use utoipa::ToSchema;

use crate::bulk::BulkError;
use crate::core::report::report;
use crate::intake::IntakeError;
use crate::intake::capture::CaptureError;
use crate::store;

/// The body of every error response of the API.
#[derive(Debug, Serialize, ToSchema)]
pub struct ErrorBody {
    /// The error and its causes.
    pub error: String,
}

/// A failed API request: its status and the error that caused it.
#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    message: String,
}

impl ApiError {
    pub fn new(status: StatusCode, error: &dyn std::error::Error) -> Self {
        Self {
            status,
            message: report(error),
        }
    }

    pub fn not_found(what: &str) -> Self {
        Self {
            status: StatusCode::NOT_FOUND,
            message: format!("{what} does not exist"),
        }
    }

    pub fn bad_request(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            message: message.into(),
        }
    }

    pub fn unprocessable(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::UNPROCESSABLE_ENTITY,
            message: message.into(),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        if self.status.is_server_error() {
            tracing::error!(status = %self.status, error = %self.message, "request failed");
        }
        (
            self.status,
            Json(ErrorBody {
                error: self.message,
            }),
        )
            .into_response()
    }
}

impl From<store::Error> for ApiError {
    fn from(error: store::Error) -> Self {
        Self::new(store_status(&error), &error)
    }
}

impl From<IntakeError> for ApiError {
    fn from(error: IntakeError) -> Self {
        let status = match &error {
            IntakeError::Store(store) => store_status(store),
            IntakeError::NotFound { .. } => StatusCode::NOT_FOUND,
            IntakeError::WrongStatus { .. }
            | IntakeError::Exists { .. }
            | IntakeError::Blocked { .. }
            | IntakeError::Duplicate { .. } => StatusCode::CONFLICT,
            IntakeError::InvalidDraft { .. }
            | IntakeError::Unsupported { .. }
            | IntakeError::Format { .. } => StatusCode::UNPROCESSABLE_ENTITY,
            IntakeError::Proposal { .. }
            | IntakeError::Payload { .. }
            | IntakeError::Io { .. }
            | IntakeError::Trash(_)
            | IntakeError::Task(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        Self::new(status, &error)
    }
}

impl From<CaptureError> for ApiError {
    fn from(error: CaptureError) -> Self {
        match error {
            CaptureError::PhotoType { .. } => Self::new(StatusCode::UNSUPPORTED_MEDIA_TYPE, &error),
            CaptureError::Isbn { .. } => Self::new(StatusCode::UNPROCESSABLE_ENTITY, &error),
            CaptureError::Lookup { .. } => Self::new(StatusCode::BAD_GATEWAY, &error),
            CaptureError::Intake(intake) => intake.into(),
        }
    }
}

impl From<BulkError> for ApiError {
    fn from(error: BulkError) -> Self {
        let status = match &error {
            BulkError::Store(store) => store_status(store),
            BulkError::NotFound { .. } | BulkError::NothingToUndo => StatusCode::NOT_FOUND,
            BulkError::Changed => StatusCode::CONFLICT,
            BulkError::Invalid { .. } | BulkError::Fields(_) => StatusCode::UNPROCESSABLE_ENTITY,
        };
        Self::new(status, &error)
    }
}

impl From<MultipartError> for ApiError {
    fn from(error: MultipartError) -> Self {
        Self {
            status: error.status(),
            message: error.body_text(),
        }
    }
}

fn store_status(error: &store::Error) -> StatusCode {
    match error {
        store::Error::NotFound { .. } => StatusCode::NOT_FOUND,
        store::Error::Conflict { .. } => StatusCode::CONFLICT,
        store::Error::BrokenReference { .. }
        | store::Error::Invalid { .. }
        | store::Error::Fields(_) => StatusCode::UNPROCESSABLE_ENTITY,
        store::Error::Open { .. } | store::Error::Migrate(_) | store::Error::Database(_) => {
            StatusCode::INTERNAL_SERVER_ERROR
        }
    }
}
