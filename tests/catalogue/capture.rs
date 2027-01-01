use axum::body::Body;
use axum::http::{StatusCode, header};
use std::time::Duration;

use folio::core::model::intake::{IntakeId, IntakeStatus, StoredIntakeEntry};
use folio::core::model::item::ItemKind;
use folio::intake::apply::apply;
use folio::intake::proposal::Draft;
use folio::intake::review::edit;
use folio::store;
use serde_json::{Value, json};
use wiremock::matchers::any;
use wiremock::{Mock, ResponseTemplate};

use crate::support::{Archive, ISBN, hashed_file, json, request, send};

/// The configuration of an archive whose lookups go to Open Library only.
const OPEN_LIBRARY_ONLY: &str = "[sources]\nuser_agent_contact = \"tests@example.org\"\n\
                                 loc.enabled = false\nlocnames.enabled = false";

const BOUNDARY: &str = "folio-test-boundary";
const UUID: &str = "5f0c2b8e-7d1a-4c3e-9b2f-0a1b2c3d4e5f";

/// A multipart body with a `capture` part and one `photo` part per type and content.
pub fn upload(capture: &Value, photos: &[(&str, &[u8])]) -> Body {
    let mut body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"capture\"\r\n\
         Content-Type: application/json\r\n\r\n{capture}\r\n"
    )
    .into_bytes();
    for (content_type, bytes) in photos {
        body.extend(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"photo\"; \
                 filename=\"photo\"\r\nContent-Type: {content_type}\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend(*bytes);
        body.extend(b"\r\n");
    }
    body.extend(format!("--{BOUNDARY}--\r\n").as_bytes());
    Body::from(body)
}

pub fn post_capture(body: Body) -> axum::http::Request<Body> {
    request("POST", "/api/captures")
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .body(body)
        .unwrap()
}

/// The entry once the identification that its upload started has stored a proposal or an
/// error.
async fn settled(archive: &Archive, id: IntakeId) -> StoredIntakeEntry {
    for _ in 0..500 {
        let stored = store::intake::get(&archive.intake.pool, id)
            .await
            .unwrap()
            .unwrap();
        if stored.entry.status != IntakeStatus::Pending || stored.entry.error.is_some() {
            return stored;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the identification of entry {} did not finish", id.0);
}

pub fn capture_json() -> Value {
    json!({"uuid": UUID, "isbn": "0-19-506634-0", "fields": {"condition": "fine"}})
}

#[tokio::test]
async fn a_repeated_capture_returns_the_same_acknowledgement_and_records_nothing() {
    let archive = Archive::new("").await;
    let photo: &[u8] = b"\xff\xd8\xffjpeg";
    let mut responses = Vec::new();
    for _ in 0..2 {
        let body = upload(&capture_json(), &[("image/jpeg", photo)]);
        let (status, _, body) = send(archive.capture(), post_capture(body)).await;
        responses.push((status, json(&body)));
    }
    let entries = store::intake::list(&archive.intake.pool, None)
        .await
        .unwrap();
    let stored = std::fs::read(archive.captures().join(UUID).join("0.jpg")).unwrap();
    assert_eq!(responses[0], responses[1]);
    assert_eq!(
        (
            responses[0].0,
            responses[0].1["uuid"].as_str(),
            entries.len(),
            store::intake::photos(&archive.intake.pool, entries[0].id)
                .await
                .unwrap(),
            stored,
        ),
        (
            StatusCode::OK,
            Some(UUID),
            1,
            vec![format!("{UUID}/0.jpg")],
            photo.to_vec(),
        )
    );
}

#[tokio::test]
async fn an_invalid_upload_is_refused_and_records_nothing() {
    let archive = Archive::new("").await;
    let cases = [
        (
            upload(&capture_json(), &[("application/pdf", b"%PDF")]),
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
        ),
        (upload(&json!({"isbn": ISBN}), &[]), StatusCode::BAD_REQUEST),
        (
            Body::from(format!("--{BOUNDARY}--\r\n")),
            StatusCode::BAD_REQUEST,
        ),
    ];
    for (body, expected) in cases {
        let (status, _, _) = send(archive.capture(), post_capture(body)).await;
        assert_eq!(status, expected);
    }
    assert_eq!(
        store::intake::list(&archive.intake.pool, None)
            .await
            .unwrap()
            .len(),
        0
    );
}

#[tokio::test]
async fn the_capture_listener_serves_only_the_capture_app_and_its_endpoints() {
    let archive = Archive::new("").await;
    let served = ["/", "/health", "/api/owned", "/api/copy-fields"];
    let absent = [
        "/api/intake",
        "/api/intake/1",
        "/api/search?q=a",
        "/api/settings/fields",
        "/api/items/abc/progress",
        "/api/openapi.json",
        "/opds",
        "/opds/recent",
        "/kosync/users/auth",
        "/files/abc",
        "/index.html",
        "/capture/index.html",
    ];
    for uri in served {
        let request = request("GET", uri).body(Body::empty()).unwrap();
        let (status, _, _) = send(archive.capture(), request).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
    }
    for uri in absent {
        let request = request("GET", uri).body(Body::empty()).unwrap();
        let (status, _, _) = send(archive.capture(), request).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
    }
    for uri in [
        "/api/intake/scan",
        "/api/intake/1/apply",
        "/kosync/users/create",
    ] {
        let request = request("POST", uri).body(Body::empty()).unwrap();
        let (status, _, _) = send(archive.capture(), request).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
    }
}

#[tokio::test]
async fn the_capture_listener_serves_none_of_the_manager_apps_files() {
    let archive = Archive::new("").await;
    let manager_asset = format!("/assets/{}", hashed_file("manager"));
    let get = |uri: &str| request("GET", uri).body(Body::empty()).unwrap();
    let (on_capture, _, _) = send(archive.capture(), get(&manager_asset)).await;
    let (on_ui, _, _) = send(archive.ui(), get(&manager_asset)).await;
    let (traversal, _, _) = send(
        archive.capture(),
        get(&format!("/assets/..%2F..%2Fmanager{manager_asset}")),
    )
    .await;
    assert_eq!(
        (on_capture, on_ui, traversal),
        (StatusCode::NOT_FOUND, StatusCode::OK, StatusCode::NOT_FOUND)
    );
}

#[tokio::test]
async fn the_capture_listener_refuses_other_hosts_and_cross_site_posts() {
    let archive = Archive::new("[server]\nhosts = [\"192.0.2.10\"]").await;
    let cases = [
        (
            "evil.example",
            "https://evil.example",
            StatusCode::MISDIRECTED_REQUEST,
        ),
        ("192.0.2.10", "https://evil.example", StatusCode::FORBIDDEN),
        ("192.0.2.10", "https://192.0.2.10", StatusCode::OK),
    ];
    for (host, origin, expected) in cases {
        let mut request = post_capture(upload(&capture_json(), &[]));
        let headers = request.headers_mut();
        headers.insert(header::HOST, host.parse().unwrap());
        headers.insert(header::ORIGIN, origin.parse().unwrap());
        let (status, _, _) = send(archive.capture(), request).await;
        assert_eq!(status, expected, "{host} {origin}");
    }
}

#[tokio::test]
async fn an_applied_capture_is_a_physical_item_in_the_owned_list() {
    let archive = Archive::new(OPEN_LIBRARY_ONLY).await;
    archive.mount_sources().await;
    let (_, _, body) = send(
        archive.capture(),
        post_capture(upload(&capture_json(), &[])),
    )
    .await;
    let id = IntakeId(json(&body)["entry"].as_i64().unwrap());
    let identified = settled(&archive, id).await;
    let draft: Draft =
        serde_json::from_value(identified.entry.proposal.unwrap()["draft"].clone()).unwrap();
    edit(&archive.intake, id, draft).await.unwrap();
    let applied = apply(&archive.intake, id).await.unwrap();
    let item = store::items::get(
        &mut store::acquire(&archive.intake.pool).await.unwrap(),
        &applied.item,
    )
    .await
    .unwrap()
    .unwrap();

    let owned = |since: i64| {
        request("GET", &format!("/api/owned?since={since}"))
            .body(Body::empty())
            .unwrap()
    };
    let (_, _, first) = send(archive.capture(), owned(0)).await;
    let first = json(&first);
    let cursor = first["cursor"].as_i64().unwrap();
    let (_, _, second) = send(archive.capture(), owned(cursor)).await;
    assert_eq!(
        (
            item.item.kind,
            item.item.fields.get("condition").cloned(),
            item.file,
            applied.file,
            first["entries"][0]["isbns"].clone(),
            json(&second)["entries"].as_array().map(Vec::len),
        ),
        (
            ItemKind::Physical,
            Some(json!("fine")),
            None,
            None,
            json!([ISBN, "9780195067514"]),
            Some(0),
        )
    );
}

#[tokio::test]
async fn an_uploaded_capture_is_identified_after_the_response() {
    let archive = Archive::new(OPEN_LIBRARY_ONLY).await;
    archive.mount_sources().await;
    let (status, _, body) = send(
        archive.capture(),
        post_capture(upload(&capture_json(), &[])),
    )
    .await;
    let id = IntakeId(json(&body)["entry"].as_i64().unwrap());
    let identified = settled(&archive, id).await;
    let proposal = identified.entry.proposal.unwrap();
    assert_eq!(
        (
            status,
            identified.entry.status,
            identified.entry.error,
            proposal["draft"]["edition"]["title_proper"].clone(),
            proposal["draft"]["edition"]["cover_url"].clone(),
            proposal["draft"]["item"]["fields"].clone(),
        ),
        (
            StatusCode::OK,
            IntakeStatus::Review,
            None,
            json!("The Decline of the West"),
            json!("https://covers.test/b/id/121686-L.jpg"),
            json!({"condition": "fine"}),
        )
    );
}

#[tokio::test]
async fn a_capture_whose_lookups_fail_stays_pending_with_the_error() {
    let archive = Archive::new(OPEN_LIBRARY_ONLY).await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(503))
        .mount(&archive.server)
        .await;
    let (status, _, body) = send(
        archive.capture(),
        post_capture(upload(&capture_json(), &[])),
    )
    .await;
    let id = IntakeId(json(&body)["entry"].as_i64().unwrap());
    let stored = settled(&archive, id).await;
    assert_eq!(
        (
            status,
            stored.entry.status,
            stored.entry.proposal,
            stored.entry.error.is_some(),
        ),
        (StatusCode::OK, IntakeStatus::Pending, None, true)
    );
}

#[tokio::test]
async fn a_capture_photo_is_served_by_entry_and_index() {
    let archive = Archive::new("").await;
    let jpeg: &[u8] = b"\xff\xd8\xffjpeg";
    let png: &[u8] = b"\x89PNG\r\n";
    let body = upload(&capture_json(), &[("image/jpeg", jpeg), ("image/png", png)]);
    let (_, _, ack) = send(archive.capture(), post_capture(body)).await;
    let entry = json(&ack)["entry"].as_i64().unwrap();
    let cases: [(String, StatusCode, Option<&str>, &[u8]); 5] = [
        (
            format!("/api/intake/{entry}/photos/0"),
            StatusCode::OK,
            Some("image/jpeg"),
            jpeg,
        ),
        (
            format!("/api/intake/{entry}/photos/1"),
            StatusCode::OK,
            Some("image/png"),
            png,
        ),
        (
            format!("/api/intake/{entry}/photos/2"),
            StatusCode::NOT_FOUND,
            None,
            b"",
        ),
        (
            "/api/intake/999/photos/0".to_owned(),
            StatusCode::NOT_FOUND,
            None,
            b"",
        ),
        (
            format!("/api/intake/{entry}/photos/..%2F0"),
            StatusCode::BAD_REQUEST,
            None,
            b"",
        ),
    ];
    for (uri, expected_status, expected_type, expected_body) in cases {
        let request = request("GET", &uri).body(Body::empty()).unwrap();
        let (status, headers, body) = send(archive.ui(), request).await;
        let content_type = headers
            .get(header::CONTENT_TYPE)
            .filter(|_| status.is_success())
            .map(|value| value.to_str().unwrap());
        assert_eq!(status, expected_status, "{uri}");
        if status.is_success() {
            assert_eq!(
                (content_type, body.as_ref()),
                (expected_type, expected_body),
                "{uri}"
            );
        }
    }
    let on_capture = request("GET", &format!("/api/intake/{entry}/photos/0"))
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        send(archive.capture(), on_capture).await.0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn the_capture_listener_lists_the_enabled_fields_of_a_physical_copy() {
    let archive = Archive::new(
        "[[fields]]\nname = \"shelf_mark\"\napplies_to = \"item\"\ntype = \"text\"\n\n\
         [[fields]]\nname = \"reading_notes\"\napplies_to = \"work\"\ntype = \"text\"\n\n\
         [[fields]]\nname = \"condition\"\napplies_to = \"physical\"\ntype = \"enum\"\n\
         values = [\"fine\", \"good\"]\n\n\
         [[fields]]\nname = \"provenance\"\napplies_to = \"physical\"\ntype = \"text\"\n\
         enabled = false",
    )
    .await;
    let request = request("GET", "/api/copy-fields")
        .body(Body::empty())
        .unwrap();
    let (status, _, body) = send(archive.capture(), request).await;
    let names: Vec<Value> = json(&body)
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["name"].clone())
        .collect();
    assert_eq!(
        (status, names),
        (
            StatusCode::OK,
            vec![json!("shelf_mark"), json!("condition")]
        )
    );
}
