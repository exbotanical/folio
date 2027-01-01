//! The embedded build of the web apps, `web/dist`: each app in its own directory, the manager
//! app under `manager/` and the phone capture app under `capture/`, with its content-hashed
//! files under its own `assets/`, so that a listener serves the files of its app only. Each
//! page's base element names the forwarded path prefix, under which the page's relative URLs
//! resolve.

use axum::Router;
use axum::extract::Path;
use axum::http::{HeaderName, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use rust_embed::Embed;

use super::prefix::Prefix;

#[derive(Embed)]
#[folder = "web/dist/"]
struct Build;

const INDEX: &str = "index.html";

/// The directory of an app's content-hashed files, whose content never changes at one path.
const HASHED: &str = "assets";

const IMMUTABLE: HeaderValue = HeaderValue::from_static("public, max-age=31536000, immutable");
const REVALIDATE: HeaderValue = HeaderValue::from_static("no-cache");
const HTML: HeaderValue = HeaderValue::from_static("text/html");
/// Keeps a base element that markup injected into a page adds from naming another origin.
const BASE_POLICY: HeaderValue = HeaderValue::from_static("base-uri 'self'");
const VARY_PREFIX: HeaderValue = HeaderValue::from_static("x-forwarded-prefix");

/// The manager app.
pub fn manager<S: Clone + Send + Sync + 'static>() -> Router<S> {
    app("manager")
}

/// The phone capture app.
pub fn capture<S: Clone + Send + Sync + 'static>() -> Router<S> {
    app("capture")
}

/// The app built into `directory`: its `index.html` at `/`, with its base element at the
/// forwarded prefix, the other files at the top of the directory, and its hashed files under
/// `/assets/`.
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
        .route(
            "/",
            get(move |prefix: Prefix| async move { page(&index, &prefix) }),
        )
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

fn page(path: &str, prefix: &Prefix) -> Response {
    let Some(file) = Build::get(path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let body = with_base(&String::from_utf8_lossy(&file.data), prefix);
    let headers: [(HeaderName, HeaderValue); 4] = [
        (header::CONTENT_TYPE, HTML),
        (header::CACHE_CONTROL, REVALIDATE),
        (header::CONTENT_SECURITY_POLICY, BASE_POLICY),
        (header::VARY, VARY_PREFIX),
    ];
    (headers, body).into_response()
}

/// `page` with its first base element replaced by one at `prefix`.
fn with_base(page: &str, prefix: &Prefix) -> String {
    let Some(start) = page.find("<base ") else {
        return page.to_owned();
    };
    let Some(length) = page[start..].find('>') else {
        return page.to_owned();
    };
    format!(
        "{}<base href=\"{}/\" />{}",
        &page[..start],
        prefix.as_str(),
        &page[start + length + 1..]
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

#[cfg(test)]
mod tests {
    use axum::http::HeaderMap;

    use super::*;

    #[test]
    fn the_base_element_names_the_prefix() {
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-prefix", HeaderValue::from_static("/folio"));
        let prefix = Prefix::from_headers(&headers);
        let cases = [
            (
                "<head><base href=\"/\" /><title>t</title>",
                &prefix,
                "<head><base href=\"/folio/\" /><title>t</title>",
            ),
            (
                "<base href=\"/\">",
                &Prefix::default(),
                "<base href=\"/\" />",
            ),
            ("<head></head>", &prefix, "<head></head>"),
        ];
        for (page, prefix, expected) in cases {
            assert_eq!(with_base(page, prefix), expected, "{page}");
        }
    }
}
