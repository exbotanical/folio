use std::sync::atomic::Ordering;

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::support::{Archive, call, created, draft, filed, write_pdf};

/// Files the abridged Decline of the West as an EPUB and a PDF of one edition, and adds a lent
/// physical copy of it; returns the work, the EPUB's and the PDF's applies, and the copy.
async fn two_formats_and_a_copy(archive: &Archive) -> (i64, Value, Value, Value) {
    let epub = filed(archive).await;
    write_pdf(
        &archive.inbox().join("decline.pdf"),
        &["text"],
        Some("The Decline of the West"),
        None,
    );
    let (_, scanned) = call(archive, "POST", "/api/intake/scan", None).await;
    let id = scanned["entries"][0].as_i64().unwrap();
    call(
        archive,
        "PUT",
        &format!("/api/intake/{id}/draft"),
        Some(draft()),
    )
    .await;
    let (_, pdf) = call(archive, "POST", &format!("/api/intake/{id}/apply"), None).await;
    let copy = created(
        archive,
        "/api/items",
        json!({"edition": epub["edition"], "kind": "physical"}),
    )
    .await;
    created(
        archive,
        &format!("/api/items/{}/loans", copy["id"].as_str().unwrap()),
        json!({"borrower": "Ada", "loaned_at": "2026-12-01"}),
    )
    .await;
    (epub["work"].as_i64().unwrap(), epub, pdf, copy)
}

async fn status_of(archive: &Archive, uri: &str) -> StatusCode {
    call(archive, "GET", uri, None).await.0
}

#[tokio::test]
async fn deleting_a_work_removes_its_catalogue_rows_and_moves_its_files_to_the_trash() {
    let archive = Archive::new("").await;
    let (work, epub, pdf, copy) = two_formats_and_a_copy(&archive).await;
    let mut names = vec![
        epub["file"].as_str().unwrap().to_owned(),
        pdf["file"].as_str().unwrap().to_owned(),
    ];
    names.sort();
    let (deleted, _) = call(&archive, "DELETE", &format!("/api/works/{work}"), None).await;
    let mut gone = Vec::new();
    for uri in [
        format!("/api/works/{work}"),
        format!("/api/editions/{}", epub["edition"]),
        format!("/api/items/{}", epub["item"].as_str().unwrap()),
        format!("/api/items/{}", pdf["item"].as_str().unwrap()),
        format!("/api/items/{}", copy["id"].as_str().unwrap()),
    ] {
        gone.push(status_of(&archive, &uri).await);
    }
    let (_, agents) = call(&archive, "GET", "/api/agents", None).await;
    let (_, search) = call(&archive, "GET", "/api/search?q=decline", None).await;
    assert_eq!(
        (
            deleted,
            gone,
            archive.files(),
            archive.trash.names(),
            agents["total"].as_i64().unwrap() > 0,
            search.as_array().map(Vec::len),
        ),
        (
            StatusCode::NO_CONTENT,
            vec![StatusCode::NOT_FOUND; 5],
            Vec::<String>::new(),
            names,
            true,
            Some(0),
        )
    );
}

#[tokio::test]
async fn deleting_an_item_keeps_the_edition_and_the_other_format() {
    let archive = Archive::new("").await;
    let (work, epub, pdf, copy) = two_formats_and_a_copy(&archive).await;
    let epub_item = epub["item"].as_str().unwrap();
    let (file_deleted, _) =
        call(&archive, "DELETE", &format!("/api/items/{epub_item}"), None).await;
    let trashed = archive.trash.names();
    let copy_item = copy["id"].as_str().unwrap();
    let (copy_deleted, _) =
        call(&archive, "DELETE", &format!("/api/items/{copy_item}"), None).await;
    let (_, page) = call(&archive, "GET", &format!("/api/works/{work}/page"), None).await;
    let items: Vec<Value> = page["editions"][0]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].clone())
        .collect();
    assert_eq!(
        (
            file_deleted,
            copy_deleted,
            trashed,
            archive.trash.names().len(),
            archive.files(),
            items,
        ),
        (
            StatusCode::NO_CONTENT,
            StatusCode::NO_CONTENT,
            vec![epub["file"].as_str().unwrap().to_owned()],
            1,
            vec![pdf["file"].as_str().unwrap().to_owned()],
            vec![pdf["item"].clone()],
        )
    );
}

#[tokio::test]
async fn a_failed_delete_leaves_the_files_in_the_archive() {
    let archive = Archive::new("").await;
    let (work, epub, _, _) = two_formats_and_a_copy(&archive).await;
    let (missing, _) = call(&archive, "DELETE", "/api/works/999", None).await;
    let files = archive.files();
    archive.trash.failing.store(true, Ordering::SeqCst);
    let item = epub["item"].as_str().unwrap();
    let (refused, body) = call(&archive, "DELETE", &format!("/api/items/{item}"), None).await;
    assert_eq!(
        (
            missing,
            refused,
            body["error"].is_string(),
            archive.files(),
            archive.trash.names(),
            status_of(&archive, &format!("/api/works/{work}")).await,
        ),
        (
            StatusCode::NOT_FOUND,
            StatusCode::INTERNAL_SERVER_ERROR,
            true,
            files,
            Vec::<String>::new(),
            StatusCode::OK,
        )
    );
}
