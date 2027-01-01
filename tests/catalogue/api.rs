use axum::body::Body;
use axum::http::{StatusCode, header};
use folio::formats::digest::kosync_key;
use folio::store;
use serde_json::{Value, json};

use crate::support::{
    Archive, DECLINE_OPF, ISBN, ORIGIN, call, hashed_file, request, send, write_epub,
};

/// A draft of the abridged Decline of the West.
fn draft() -> Value {
    json!({
        "work": {
            "preferred_title": "Untergang des Abendlandes",
            "work_type": "monograph",
            "contributors": [{
                "name": "Oswald Spengler",
                "role": "aut",
                "authorized_name": "Spengler, Oswald, 1880-1936",
            }],
        },
        "edition": {
            "title_proper": "The decline of the West",
            "language": "eng",
            "year": 1991,
            "identifiers": [{"scheme": "isbn13", "value": ISBN}],
        },
        "item": {"kind": "file"},
    })
}

/// Records the inbox's EPUB, gives it the draft, and applies it through the API; returns the
/// apply result.
async fn filed(archive: &Archive) -> Value {
    write_epub(&archive.inbox().join("decline.epub"), DECLINE_OPF);
    let (_, scanned) = call(archive, "POST", "/api/intake/scan", None).await;
    let id = scanned["entries"][0].as_i64().unwrap();
    call(
        archive,
        "PUT",
        &format!("/api/intake/{id}/draft"),
        Some(draft()),
    )
    .await;
    let (_, applied) = call(archive, "POST", &format!("/api/intake/{id}/apply"), None).await;
    applied
}

#[tokio::test]
async fn an_inbox_file_goes_through_the_queue_into_the_archive() {
    let archive = Archive::new("").await;
    write_epub(&archive.inbox().join("decline.epub"), DECLINE_OPF);
    let (scan_status, scanned) = call(&archive, "POST", "/api/intake/scan", None).await;
    let id = scanned["entries"][0].as_i64().unwrap();
    let (_, listed) = call(&archive, "GET", "/api/intake?status=pending", None).await;
    let (edit_status, edited) = call(
        &archive,
        "PUT",
        &format!("/api/intake/{id}/draft"),
        Some(draft()),
    )
    .await;
    let (apply_status, applied) =
        call(&archive, "POST", &format!("/api/intake/{id}/apply"), None).await;
    let (reject_status, _) =
        call(&archive, "POST", &format!("/api/intake/{id}/reject"), None).await;
    let (_, entry) = call(&archive, "GET", &format!("/api/intake/{id}"), None).await;
    assert_eq!(
        (
            scan_status,
            listed.as_array().map(Vec::len),
            listed[0]["source"].clone(),
            edit_status,
            edited["status"].clone(),
            edited["proposal"]["draft"]["edition"]["year"].clone(),
            apply_status,
            applied["source_removed"].clone(),
            reject_status,
            entry["status"].clone(),
        ),
        (
            StatusCode::OK,
            Some(1),
            json!("inbox"),
            StatusCode::OK,
            json!("review"),
            json!(1991),
            StatusCode::OK,
            json!(true),
            StatusCode::CONFLICT,
            json!("applied"),
        )
    );
}

#[tokio::test]
async fn a_saved_draft_counts_the_non_filing_characters_of_its_title_unless_it_gives_a_count() {
    let cases = [
        ("The decline of the West", None, 4),
        ("Decline of the West", None, 0),
        ("The decline of the West", Some(0), 0),
        ("Decline of the West", Some(2), 2),
    ];
    for (title, given, expected) in cases {
        let archive = Archive::new("").await;
        write_epub(&archive.inbox().join("decline.epub"), DECLINE_OPF);
        let (_, scanned) = call(&archive, "POST", "/api/intake/scan", None).await;
        let id = scanned["entries"][0].as_i64().unwrap();
        let mut body = draft();
        body["edition"]["title_proper"] = json!(title);
        if let Some(count) = given {
            body["edition"]["non_filing"] = json!(count);
        }
        let (_, edited) = call(
            &archive,
            "PUT",
            &format!("/api/intake/{id}/draft"),
            Some(body),
        )
        .await;
        let (_, applied) = call(&archive, "POST", &format!("/api/intake/{id}/apply"), None).await;
        let edition = applied["edition"].as_i64().unwrap();
        let (_, stored) = call(&archive, "GET", &format!("/api/editions/{edition}"), None).await;
        assert_eq!(
            (
                edited["proposal"]["draft"]["edition"]["non_filing"].clone(),
                stored["non_filing"].clone(),
            ),
            (json!(expected), json!(expected)),
            "{title} with {given:?}"
        );
    }
}

#[tokio::test]
async fn an_archive_file_is_served_whole_and_in_ranges() {
    let archive = Archive::new("").await;
    let applied = filed(&archive).await;
    let item = applied["item"].as_str().unwrap().to_owned();
    let bytes = std::fs::read(archive.root().join(applied["file"].as_str().unwrap())).unwrap();
    let file = |uri: &str, range: Option<&str>| {
        let mut builder = request("GET", uri);
        if let Some(range) = range {
            builder = builder.header(header::RANGE, range);
        }
        builder.body(Body::empty()).unwrap()
    };
    let uri = format!("/files/{item}");
    let (status, headers, body) = send(archive.ui(), file(&uri, None)).await;
    let (partial, _, first) = send(archive.ui(), file(&uri, Some("bytes=0-3"))).await;
    let (missing, _, _) = send(archive.ui(), file("/files/none", None)).await;
    assert_eq!(
        (
            status,
            headers[header::CONTENT_TYPE].to_str().unwrap(),
            body.to_vec() == bytes,
            partial,
            first.to_vec(),
            missing,
        ),
        (
            StatusCode::OK,
            "application/epub+zip",
            true,
            StatusCode::PARTIAL_CONTENT,
            bytes[..4].to_vec(),
            StatusCode::NOT_FOUND,
        )
    );
}

#[tokio::test]
async fn a_filed_work_is_found_and_its_reading_progress_is_matched_by_partial_md5() {
    let archive = Archive::new("").await;
    let applied = filed(&archive).await;
    let item = applied["item"].as_str().unwrap().to_owned();
    let path = archive.root().join(applied["file"].as_str().unwrap());
    let (_, found) = call(&archive, "GET", "/api/search?q=spengler", None).await;
    store::kosync::add_user(&archive.intake.pool, "reader", &kosync_key("secret"))
        .await
        .unwrap();
    let document = folio::formats::digest::partial_md5(&path).unwrap();
    let progress =
        json!({"document": document, "progress": "p", "percentage": 0.5, "device": "Kobo"});
    let put = request("PUT", "/kosync/syncs/progress")
        .header("x-auth-user", "reader")
        .header("x-auth-key", kosync_key("secret"))
        .body(Body::from(progress.to_string()))
        .unwrap();
    send(archive.ui(), put).await;
    let (_, read) = call(
        &archive,
        "GET",
        &format!("/api/items/{item}/progress"),
        None,
    )
    .await;
    assert_eq!(
        (
            found[0]["preferred_title"].clone(),
            read[0]["username"].clone(),
            read[0]["percentage"].clone(),
        ),
        (
            json!("Untergang des Abendlandes"),
            json!("reader"),
            json!(0.5)
        )
    );
}

#[tokio::test]
async fn errors_carry_their_status() {
    let archive = Archive::new("").await;
    let cases = [
        ("GET", "/api/intake/99", None, StatusCode::NOT_FOUND),
        (
            "POST",
            "/api/intake/99/identify",
            None,
            StatusCode::NOT_FOUND,
        ),
        ("POST", "/api/intake/99/apply", None, StatusCode::NOT_FOUND),
        (
            "PUT",
            "/api/intake/99/draft",
            Some(draft()),
            StatusCode::NOT_FOUND,
        ),
        (
            "POST",
            "/api/intake/physical",
            Some(json!({"isbn": "123"})),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            "GET",
            "/api/items/none/progress",
            None,
            StatusCode::NOT_FOUND,
        ),
        (
            "GET",
            "/api/intake?status=lost",
            None,
            StatusCode::BAD_REQUEST,
        ),
    ];
    for (method, uri, body, expected) in cases {
        let (status, response) = call(&archive, method, uri, body).await;
        assert_eq!(status, expected, "{method} {uri}");
        if status != StatusCode::BAD_REQUEST {
            assert!(response["error"].is_string(), "{method} {uri}");
        }
    }
}

#[tokio::test]
async fn a_pending_entry_cannot_be_applied_and_an_applied_one_cannot_be_identified() {
    let archive = Archive::new("").await;
    write_epub(&archive.inbox().join("decline.epub"), DECLINE_OPF);
    let (_, scanned) = call(&archive, "POST", "/api/intake/scan", None).await;
    let id = scanned["entries"][0].as_i64().unwrap();
    let (pending, _) = call(&archive, "POST", &format!("/api/intake/{id}/apply"), None).await;
    call(
        &archive,
        "PUT",
        &format!("/api/intake/{id}/draft"),
        Some(draft()),
    )
    .await;
    call(&archive, "POST", &format!("/api/intake/{id}/apply"), None).await;
    let (identify, _) = call(
        &archive,
        "POST",
        &format!("/api/intake/{id}/identify"),
        None,
    )
    .await;
    let (edit, _) = call(
        &archive,
        "PUT",
        &format!("/api/intake/{id}/draft"),
        Some(draft()),
    )
    .await;
    assert_eq!(
        (pending, identify, edit),
        (
            StatusCode::CONFLICT,
            StatusCode::CONFLICT,
            StatusCode::CONFLICT
        )
    );
}

#[tokio::test]
async fn settings_health_the_manager_app_and_the_openapi_document_are_served() {
    let archive = Archive::new("").await;
    let (_, fields) = call(&archive, "GET", "/api/settings/fields", None).await;
    let (_, genres) = call(&archive, "GET", "/api/settings/genres", None).await;
    let (_, forms) = call(&archive, "GET", "/api/settings/forms", None).await;
    let (_, document) = call(&archive, "GET", "/api/openapi.json", None).await;
    let get = |uri: &str| request("GET", uri).body(Body::empty()).unwrap();
    let manager_asset = format!("/assets/{}", hashed_file("manager"));
    let capture_asset = format!("/assets/{}", hashed_file("capture"));
    let (_, asset_headers, _) = send(archive.ui(), get(&manager_asset)).await;
    let (_, capture_headers, _) = send(archive.capture(), get(&capture_asset)).await;
    let (missing_asset, _, _) = send(archive.ui(), get("/assets/missing-0000.js")).await;
    assert_eq!(
        (
            asset_headers[header::CACHE_CONTROL].to_str().unwrap(),
            capture_headers[header::CACHE_CONTROL].to_str().unwrap(),
            missing_asset,
        ),
        (
            "public, max-age=31536000, immutable",
            "public, max-age=31536000, immutable",
            StatusCode::NOT_FOUND,
        )
    );
    let (health, _, ok) = send(archive.ui(), get("/health")).await;
    let (index, headers, _) = send(archive.ui(), get("/")).await;
    assert_eq!(
        (
            fields.as_array().map(Vec::len),
            genres["subjects"].as_array().map(Vec::len),
            forms["monograph_fallback"].clone(),
            document["paths"]["/api/captures"]["post"]["tags"].clone(),
            health,
            ok.to_vec(),
            index,
            headers[header::CONTENT_TYPE].to_str().unwrap(),
        ),
        (
            Some(10),
            Some(21),
            json!("treatise"),
            json!(["captures"]),
            StatusCode::OK,
            b"ok".to_vec(),
            StatusCode::OK,
            "text/html",
        )
    );
}

#[tokio::test]
async fn the_ui_listener_refuses_other_hosts_and_cross_site_changes() {
    let archive = Archive::new("").await;
    let cases = [
        (
            "GET",
            "evil.example:8350",
            None,
            None,
            StatusCode::MISDIRECTED_REQUEST,
        ),
        ("GET", "localhost:8350", None, None, StatusCode::OK),
        (
            "POST",
            "127.0.0.1:8350",
            Some("http://evil.example"),
            Some("cross-site"),
            StatusCode::FORBIDDEN,
        ),
        (
            "POST",
            "127.0.0.1:8350",
            Some("http://evil.example"),
            None,
            StatusCode::FORBIDDEN,
        ),
        ("POST", "127.0.0.1:8350", Some(ORIGIN), None, StatusCode::OK),
        ("POST", "127.0.0.1:8350", None, None, StatusCode::OK),
    ];
    for (method, host, origin, site, expected) in cases {
        let mut builder = axum::http::Request::builder()
            .method(method)
            .uri("/api/intake/scan")
            .header(header::HOST, host);
        if method == "GET" {
            builder = builder.uri("/api/intake");
        }
        if let Some(origin) = origin {
            builder = builder.header(header::ORIGIN, origin);
        }
        if let Some(site) = site {
            builder = builder.header("sec-fetch-site", site);
        }
        let (status, _, _) = send(archive.ui(), builder.body(Body::empty()).unwrap()).await;
        assert_eq!(status, expected, "{method} {host} {origin:?} {site:?}");
    }
}

#[tokio::test]
async fn a_physical_copy_entered_by_isbn_is_identified_for_review() {
    let archive = Archive::new(
        "[sources]\nuser_agent_contact = \"tests@example.org\"\nloc.enabled = false\n\
         locnames.enabled = false\nwikidata.enabled = false",
    )
    .await;
    archive.mount_sources().await;
    let (status, entry) = call(
        &archive,
        "POST",
        "/api/intake/physical",
        Some(json!({"isbn": "0195066340", "fields": {"binding": "paperback"}})),
    )
    .await;
    assert_eq!(
        (
            status,
            entry["status"].clone(),
            entry["source"].clone(),
            entry["capture"]["isbn"].clone(),
            entry["proposal"]["draft"]["item"]["kind"].clone(),
            entry["proposal"]["draft"]["item"]["fields"].clone(),
            entry["proposal"]["draft"]["edition"]["title_proper"].clone(),
        ),
        (
            StatusCode::CREATED,
            json!("review"),
            json!("capture"),
            json!(ISBN),
            json!("physical"),
            json!({"binding": "paperback"}),
            json!("The Decline of the West"),
        )
    );
}
