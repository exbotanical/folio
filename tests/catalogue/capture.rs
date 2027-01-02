use axum::body::Body;
use axum::http::{StatusCode, header};
use std::time::Duration;

use folio::core::model::intake::{IntakeId, IntakeStatus, StoredIntakeEntry};
use folio::core::model::item::ItemKind;
use folio::intake::apply::DuplicateChoice;
use folio::intake::proposal::Draft;
use folio::intake::review::edit;
use folio::store;
use serde_json::{Value, json};
use wiremock::matchers::{any, path};
use wiremock::{Mock, ResponseTemplate};

use crate::support::{Archive, ISBN, applied, fixture, hashed_file, json, request, send};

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
    let applied = applied(&archive, id, DuplicateChoice::Skip).await.unwrap();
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

#[tokio::test]
async fn an_isbn_lookup_summarizes_the_top_candidate_and_serves_its_kept_cover() {
    let archive = Archive::with_covers(OPEN_LIBRARY_ONLY).await;
    archive.mount_sources().await;
    let jpeg: &[u8] = b"\xff\xd8\xff\xe0cover";
    Mock::given(path("/covers/b/id/121686-L.jpg"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(jpeg))
        .mount(&archive.server)
        .await;
    let get = |uri: &str| request("GET", uri).body(Body::empty()).unwrap();
    let (status, _, body) = send(archive.capture(), get("/api/isbn/0-19-506634-0")).await;
    let summary = json(&body);
    let key = summary["cover"].as_str().unwrap_or_default().to_owned();
    let (cover_status, headers, cover) =
        send(archive.capture(), get(&format!("/api/covers/{key}"))).await;
    let entries = store::intake::list(&archive.intake.pool, None)
        .await
        .unwrap();
    assert_eq!(
        (
            status,
            summary["isbn"].clone(),
            summary["title"].clone(),
            summary["creators"].clone(),
            summary["publisher"].clone(),
            summary["year"].clone(),
            key.len(),
            cover_status,
            headers.get(header::CONTENT_TYPE).cloned(),
            cover.to_vec(),
            entries.len(),
        ),
        (
            StatusCode::OK,
            json!(ISBN),
            json!("The Decline of the West"),
            json!(["Oswald Spengler"]),
            json!("Oxford University Press"),
            json!(1991),
            64,
            StatusCode::OK,
            Some("image/jpeg".parse().unwrap()),
            jpeg.to_vec(),
            0,
        )
    );
}

#[tokio::test]
async fn an_isbn_lookup_refuses_an_invalid_isbn_and_reports_no_match_and_failed_sources() {
    let known = Archive::new(OPEN_LIBRARY_ONLY).await;
    known.mount_sources().await;
    let failing = Archive::new(OPEN_LIBRARY_ONLY).await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(503))
        .mount(&failing.server)
        .await;
    let cases = [
        (&known, "/api/isbn/12345", StatusCode::UNPROCESSABLE_ENTITY),
        (&known, "/api/isbn/9780306406157", StatusCode::NOT_FOUND),
        (&failing, "/api/isbn/9780195066340", StatusCode::BAD_GATEWAY),
        (&known, "/api/covers/not-a-key", StatusCode::NOT_FOUND),
        (
            &known,
            &format!("/api/covers/{}", "0".repeat(64)),
            StatusCode::NOT_FOUND,
        ),
    ];
    for (archive, uri, expected) in cases {
        let request = request("GET", uri).body(Body::empty()).unwrap();
        let (status, _, _) = send(archive.capture(), request).await;
        assert_eq!(status, expected, "{uri}");
    }
}

#[tokio::test]
async fn the_values_a_capture_gives_replace_those_of_the_top_candidate_in_its_draft() {
    let archive = Archive::new(OPEN_LIBRARY_ONLY).await;
    archive.mount_sources().await;
    let mut capture = capture_json();
    capture["title"] = json!("The Decline of the West, abridged");
    capture["creators"] = json!(["Oswald Spengler", "Helmut Werner"]);
    capture["year"] = json!(1962);
    let (_, _, body) = send(archive.capture(), post_capture(upload(&capture, &[]))).await;
    let id = IntakeId(json(&body)["entry"].as_i64().unwrap());
    let draft = &settled(&archive, id).await.entry.proposal.unwrap()["draft"];
    let names: Vec<&str> = draft["work"]["contributors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|person| person["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        (
            draft["edition"]["title_proper"].clone(),
            draft["edition"]["publisher"].clone(),
            draft["edition"]["year"].clone(),
            names,
        ),
        (
            json!("The Decline of the West, abridged"),
            json!("Oxford University Press"),
            json!(1962),
            vec!["Oswald Spengler", "Helmut Werner"],
        )
    );
}

#[tokio::test]
async fn a_capture_without_an_isbn_is_looked_up_by_its_title_and_author() {
    let archive = Archive::new(OPEN_LIBRARY_ONLY).await;
    Mock::given(path("/search.json"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_string(fixture("openlibrary-search-decline-of-the-west.json")),
        )
        .mount(&archive.server)
        .await;
    let capture = json!({
        "uuid": UUID,
        "title": "The Decline of the West",
        "creators": ["Spengler"],
    });
    let (_, _, body) = send(archive.capture(), post_capture(upload(&capture, &[]))).await;
    let id = IntakeId(json(&body)["entry"].as_i64().unwrap());
    let proposal = settled(&archive, id).await.entry.proposal.unwrap();
    assert!(
        !proposal["candidates"].as_array().unwrap().is_empty(),
        "{proposal}"
    );
}
