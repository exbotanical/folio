use axum::Router;
use axum::body::Body;
use axum::http::header;

use crate::support::{Archive, request, send};

/// The base element of the page at `/` of `router`, requested with `prefix` as the forwarded
/// prefix, and the response's security policy.
async fn base(router: Router, prefix: Option<&str>) -> (String, String) {
    let request = request("GET", "/");
    let request = match prefix {
        Some(prefix) => request.header("x-forwarded-prefix", prefix),
        None => request,
    };
    let (_, headers, body) = send(router, request.body(Body::empty()).unwrap()).await;
    let page = String::from_utf8(body.to_vec()).unwrap();
    let start = page.find("<base ").unwrap();
    let length = page[start..].find('>').unwrap();
    (
        page[start..=start + length].to_owned(),
        headers[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap()
            .to_owned(),
    )
}

#[tokio::test]
async fn each_page_has_its_base_at_a_valid_forwarded_prefix() {
    let archive = Archive::new("").await;
    let cases = [
        (None, "<base href=\"/\" />"),
        (Some("/folio"), "<base href=\"/folio/\" />"),
        (Some("/a/b"), "<base href=\"/a/b/\" />"),
        (Some("/folio/"), "<base href=\"/\" />"),
        (Some("/\"><script>alert(1)</script>"), "<base href=\"/\" />"),
        (Some("//evil.example"), "<base href=\"/\" />"),
    ];
    for (prefix, expected) in cases {
        for (app, router) in [("manager", archive.ui()), ("capture", archive.capture())] {
            assert_eq!(
                base(router, prefix).await,
                (expected.to_owned(), "base-uri 'self'".to_owned()),
                "{prefix:?} {app}"
            );
        }
    }
}
