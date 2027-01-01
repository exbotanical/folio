//! `KOReader` progress sync at `/kosync`, with the routes, headers, status codes, and bodies of
//! the reference server `koreader-sync-server`. Accounts come from `folio kosync add-user`, so
//! registration is refused.

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use time::OffsetDateTime;

use super::AppState;
use crate::core::model::kosync::Progress;
use crate::store::kosync;

const USER_HEADER: &str = "x-auth-user";
const KEY_HEADER: &str = "x-auth-key";

/// The errors of the reference server, with its codes and messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SyncError {
    Internal,
    Unauthorized,
    InvalidFields,
    DocumentMissing,
    RegistrationDisabled,
    DocumentNotServable,
}

impl IntoResponse for SyncError {
    fn into_response(self) -> Response {
        let (status, code, message) = match self {
            Self::Internal => (StatusCode::BAD_GATEWAY, 2000, "Unknown server error."),
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, 2001, "Unauthorized"),
            Self::InvalidFields => (StatusCode::FORBIDDEN, 2003, "Invalid request"),
            Self::DocumentMissing => (
                StatusCode::FORBIDDEN,
                2004,
                "Field 'document' not provided.",
            ),
            Self::RegistrationDisabled => (
                StatusCode::PAYMENT_REQUIRED,
                2005,
                "User registration is disabled.",
            ),
            Self::DocumentNotServable => (
                StatusCode::FORBIDDEN,
                2007,
                "Field 'document' contains characters the read route cannot serve.",
            ),
        };
        (status, Json(json!({ "code": code, "message": message }))).into_response()
    }
}

impl From<crate::store::Error> for SyncError {
    fn from(error: crate::store::Error) -> Self {
        tracing::error!(error = %crate::core::report::report(&error), "kosync request failed");
        Self::Internal
    }
}

#[derive(Debug, Deserialize)]
struct ProgressBody {
    document: Option<String>,
    progress: Option<String>,
    percentage: Option<f64>,
    device: Option<String>,
    #[serde(default)]
    device_id: Option<String>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/users/create", post(create_user))
        .route("/users/auth", get(auth))
        .route("/syncs/progress", put(put_progress))
        .route("/syncs/progress/{document}", get(get_progress))
}

async fn create_user() -> SyncError {
    SyncError::RegistrationDisabled
}

async fn auth(State(state): State<AppState>, headers: HeaderMap) -> Result<Json<Value>, SyncError> {
    authorize(&state, &headers).await?;
    Ok(Json(json!({ "authorized": "OK" })))
}

async fn put_progress(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<Value>, SyncError> {
    let username = authorize(&state, &headers).await?;
    let body: ProgressBody = serde_json::from_slice(&body).map_err(|_| SyncError::InvalidFields)?;
    let document = body
        .document
        .filter(|document| is_key(document))
        .ok_or(SyncError::DocumentMissing)?;
    if !is_servable(&document) {
        return Err(SyncError::DocumentNotServable);
    }
    let (Some(progress), Some(percentage), Some(device)) =
        (body.progress, body.percentage, body.device)
    else {
        return Err(SyncError::InvalidFields);
    };
    let timestamp = OffsetDateTime::now_utc().unix_timestamp();
    let position = Progress {
        document,
        progress,
        percentage,
        device,
        device_id: body.device_id.unwrap_or_default(),
        timestamp,
    };
    kosync::put_progress(&state.intake.pool, &username, &position).await?;
    Ok(Json(
        json!({ "document": position.document, "timestamp": timestamp }),
    ))
}

async fn get_progress(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(document): Path<String>,
) -> Result<Json<Value>, SyncError> {
    let username = authorize(&state, &headers).await?;
    if !is_key(&document) {
        return Err(SyncError::DocumentMissing);
    }
    let found = kosync::progress(&state.intake.pool, &username, &document).await?;
    Ok(Json(found.map_or_else(
        || json!({}),
        |position| {
            json!({
                "document": position.document,
                "percentage": position.percentage,
                "progress": position.progress,
                "device": position.device,
                "device_id": position.device_id,
                "timestamp": position.timestamp,
            })
        },
    )))
}

/// The user whose `x-auth-user` and `x-auth-key` headers match a stored account.
async fn authorize(state: &AppState, headers: &HeaderMap) -> Result<String, SyncError> {
    let header = |name| {
        headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .filter(|value| !value.is_empty())
    };
    let (Some(username), Some(key)) = (header(USER_HEADER), header(KEY_HEADER)) else {
        return Err(SyncError::Unauthorized);
    };
    if !is_key(username) {
        return Err(SyncError::Unauthorized);
    }
    match kosync::password_hash(&state.intake.pool, username).await? {
        Some(stored) if equal_in_constant_time(stored.as_bytes(), key.as_bytes()) => {
            Ok(username.to_owned())
        }
        _ => Err(SyncError::Unauthorized),
    }
}

/// Whether `field` is a key the reference server accepts: not empty and without a colon.
fn is_key(field: &str) -> bool {
    !field.is_empty() && !field.contains(':')
}

/// Whether the read route can serve `document`: letters, digits, and underscores only.
fn is_servable(document: &str) -> bool {
    document
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

/// Compares two keys in time that depends only on their lengths.
fn equal_in_constant_time(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .fold(0, |difference, (x, y)| difference | (x ^ y))
            == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_documents_follow_the_reference_server() {
        let cases = [
            ("0b2e7c1f", true, true),
            ("a_b", true, true),
            ("", false, true),
            ("a:b", false, false),
            ("a-b", true, false),
        ];
        for (field, key, servable) in cases {
            assert_eq!(
                (is_key(field), is_servable(field)),
                (key, servable),
                "{field}"
            );
        }
    }

    #[test]
    fn keys_compare_equal_only_when_identical() {
        let cases: [(&[u8], &[u8], bool); 4] = [
            (b"abc", b"abc", true),
            (b"abc", b"abd", false),
            (b"abc", b"ab", false),
            (b"", b"", true),
        ];
        for (a, b, expected) in cases {
            assert_eq!(equal_in_constant_time(a, b), expected);
        }
    }
}
