use std::fmt::Write as _;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use folio::core::theme::REQUIRED_TOKENS;
use serde_json::json;

use crate::support::{Archive, CAPTURE, call, request, send};

/// Writes a theme file with every required token in its dark table.
fn write_theme(archive: &Archive, id: &str, text_after: &str) {
    let mut text = String::from("name = \"Night\"\n[dark]\n");
    for token in REQUIRED_TOKENS {
        let _ = writeln!(text, "{token} = \"#101010\"");
    }
    text.push_str(text_after);
    let dir = &archive.intake.config.appearance.themes_dir;
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join(format!("{id}.toml")), text).unwrap();
}

#[tokio::test]
async fn the_appearance_lists_selects_and_serves_the_theme() {
    let archive = Archive::new("").await;
    write_theme(&archive, "night", "extra_token = \"#000\"\n");
    write_theme(&archive, "broken", "[colours]\nbg = \"#000\"\n");
    let (_, initial) = call(&archive, "GET", "/api/appearance", None).await;
    let (selected, view) = call(
        &archive,
        "PUT",
        "/api/appearance",
        Some(json!({"theme": "night", "mode": "dark"})),
    )
    .await;
    let (unknown, _) = call(
        &archive,
        "PUT",
        "/api/appearance",
        Some(json!({"theme": "missing"})),
    )
    .await;
    let (invalid, _) = call(
        &archive,
        "PUT",
        "/api/appearance",
        Some(json!({"theme": "broken"})),
    )
    .await;
    let get = |uri: &str| request("GET", uri).body(Body::empty()).unwrap();
    let (status, headers, css) = send(archive.ui(), get("/api/appearance/theme.css")).await;
    let etag = headers[header::ETAG].to_str().unwrap().to_owned();
    let cached = request("GET", "/api/appearance/theme.css")
        .header(header::IF_NONE_MATCH, &etag)
        .body(Body::empty())
        .unwrap();
    let (unchanged, _, _) = send(archive.ui(), cached).await;
    let on_capture = Request::builder()
        .uri("/api/appearance")
        .header(header::HOST, CAPTURE)
        .body(Body::empty())
        .unwrap();
    let (capture, _, _) = send(archive.capture(), on_capture).await;
    let css = String::from_utf8(css.to_vec()).unwrap();
    let ids: Vec<(String, bool, usize)> = view["themes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|theme| {
            (
                theme["id"].as_str().unwrap().to_owned(),
                theme["valid"].as_bool().unwrap(),
                theme["warnings"].as_array().unwrap().len(),
            )
        })
        .collect();
    assert_eq!(
        (
            initial["theme"].clone(),
            initial["mode"].clone(),
            selected,
            view["theme"].clone(),
            view["mode"].clone(),
            ids,
            unknown,
            invalid,
        ),
        (
            json!("default"),
            json!("system"),
            StatusCode::OK,
            json!("night"),
            json!("dark"),
            vec![
                ("default".to_owned(), true, 0),
                ("broken".to_owned(), false, 0),
                ("night".to_owned(), true, 1),
            ],
            StatusCode::UNPROCESSABLE_ENTITY,
            StatusCode::UNPROCESSABLE_ENTITY,
        )
    );
    assert_eq!(
        (
            status,
            headers[header::CACHE_CONTROL].to_str().unwrap(),
            headers[header::CONTENT_TYPE].to_str().unwrap(),
            css.contains("--bg: #101010;"),
            css.contains("--radius-1: 7px;"),
            unchanged,
            capture,
        ),
        (
            StatusCode::OK,
            "no-cache",
            "text/css; charset=utf-8",
            true,
            true,
            StatusCode::NOT_MODIFIED,
            StatusCode::NOT_FOUND,
        )
    );
}
