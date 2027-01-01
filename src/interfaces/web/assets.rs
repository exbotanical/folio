//! The embedded build of the web apps, `web/dist`: the manager app at the top of the build and
//! the phone capture app under `capture/`, which share the content-hashed files under `assets/`.

use axum::Router;
use axum::http::{HeaderValue, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use rust_embed::Embed;

#[derive(Embed)]
#[folder = "web/dist/"]
struct Build;

const INDEX: &str = "index.html";
const CAPTURE: &str = "capture";

/// The directory of the build's content-hashed files, whose content never changes at one path.
const HASHED: &str = "assets";

const IMMUTABLE: HeaderValue = HeaderValue::from_static("public, max-age=31536000, immutable");
const REVALIDATE: HeaderValue = HeaderValue::from_static("no-cache");

/// The manager app: its `index.html` at `/`, the other files at the top of the build, and the
/// hashed files.
pub fn manager<S: Clone + Send + Sync + 'static>() -> Router<S> {
    let files = Build::iter()
        .filter(|path| !path.contains('/') && path != INDEX)
        .fold(Router::new(), |router, path| {
            let name = path.into_owned();
            router.route(&format!("/{name}"), get(move || async move { file(&name) }))
        });
    files
        .route("/", get(|| async { file(INDEX) }))
        .route(&format!("/{HASHED}/{{*path}}"), get(hashed))
}

/// The capture app: `capture/index.html` at `/`, the other files of `capture/` at the top, and
/// the hashed files.
pub fn capture<S: Clone + Send + Sync + 'static>() -> Router<S> {
    let prefix = format!("{CAPTURE}/");
    let index = format!("{prefix}{INDEX}");
    let files = Build::iter()
        .filter_map(|path| {
            let name = path.strip_prefix(&prefix)?;
            (!name.contains('/') && name != INDEX).then(|| name.to_owned())
        })
        .fold(Router::new(), |router, name| {
            let path = format!("{prefix}{name}");
            router.route(&format!("/{name}"), get(move || async move { file(&path) }))
        });
    files
        .route("/", get(move || async move { file(&index) }))
        .route(&format!("/{HASHED}/{{*path}}"), get(hashed))
}

async fn hashed(uri: Uri) -> Response {
    file(uri.path().trim_start_matches('/'))
}

fn file(path: &str) -> Response {
    let Some(file) = Build::get(path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(content_type) = HeaderValue::from_str(file.metadata.mimetype()) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let cache = if path.starts_with(&format!("{HASHED}/")) {
        IMMUTABLE
    } else {
        REVALIDATE
    };
    (
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, cache),
        ],
        file.data,
    )
        .into_response()
}
