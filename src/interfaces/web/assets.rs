//! The embedded build of the web apps, `web/dist`: each app in its own directory, the manager
//! app under `manager/` and the phone capture app under `capture/`, with its content-hashed
//! files under its own `assets/`, so that a listener serves the files of its app only.

use axum::Router;
use axum::extract::Path;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use rust_embed::Embed;

#[derive(Embed)]
#[folder = "web/dist/"]
struct Build;

const INDEX: &str = "index.html";

/// The directory of an app's content-hashed files, whose content never changes at one path.
const HASHED: &str = "assets";

const IMMUTABLE: HeaderValue = HeaderValue::from_static("public, max-age=31536000, immutable");
const REVALIDATE: HeaderValue = HeaderValue::from_static("no-cache");

/// The manager app.
pub fn manager<S: Clone + Send + Sync + 'static>() -> Router<S> {
    app("manager")
}

/// The phone capture app.
pub fn capture<S: Clone + Send + Sync + 'static>() -> Router<S> {
    app("capture")
}

/// The app built into `directory`: its `index.html` at `/`, the other files at the top of the
/// directory, and its hashed files under `/assets/`.
fn app<S: Clone + Send + Sync + 'static>(directory: &'static str) -> Router<S> {
    let prefix = format!("{directory}/");
    let files = Build::iter()
        .filter_map(|path| {
            let name = path.strip_prefix(&prefix)?;
            (!name.contains('/') && name != INDEX).then(|| name.to_owned())
        })
        .fold(Router::new(), |router, name| {
            let path = format!("{prefix}{name}");
            router.route(&format!("/{name}"), get(move || async move { file(&path) }))
        });
    let index = format!("{prefix}{INDEX}");
    files
        .route("/", get(move || async move { file(&index) }))
        .route(
            &format!("/{HASHED}/{{*path}}"),
            get(move |Path(path): Path<String>| async move {
                if path
                    .split('/')
                    .any(|segment| matches!(segment, "" | "." | ".."))
                {
                    return StatusCode::NOT_FOUND.into_response();
                }
                file(&format!("{directory}/{HASHED}/{path}"))
            }),
        )
}

fn file(path: &str) -> Response {
    let Some(file) = Build::get(path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(content_type) = HeaderValue::from_str(file.metadata.mimetype()) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let cache = if path.contains(&format!("/{HASHED}/")) {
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
