use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use folio::core::model::kosync::Progress;
use folio::formats::digest::partial_md5;
use folio::store;
use serde_json::{Value, json};
use wiremock::matchers::path;
use wiremock::{Mock, ResponseTemplate};

use crate::support::{Archive, CAPTURE, call, created, filed, request, send};

const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F'];

/// A shelf: the filed Decline of the West, with its EPUB and a physical copy in fine condition
/// on Shelf A in the Study, on loan, assigned philosophy; and Edda, without an author, a subject,
/// or items.
struct Shelf {
    archive: Archive,
    decline: i64,
    edda: i64,
    edition: i64,
    file: String,
    copy: String,
    study: i64,
    upper: i64,
    author: i64,
}

async fn shelf(archive: Archive) -> Shelf {
    let applied = filed(&archive).await;
    let decline = applied["work"].as_i64().unwrap();
    let edition = applied["edition"].as_i64().unwrap();
    let file = applied["item"].as_str().unwrap().to_owned();
    call(
        &archive,
        "PUT",
        &format!("/api/works/{decline}/subjects"),
        Some(json!({"keys": ["philosophy"]})),
    )
    .await;
    let study = created(&archive, "/api/locations", json!({"name": "Study"})).await["id"]
        .as_i64()
        .unwrap();
    let upper = created(
        &archive,
        "/api/locations",
        json!({"name": "Shelf A", "parent": study}),
    )
    .await["id"]
        .as_i64()
        .unwrap();
    let copy = created(
        &archive,
        "/api/items",
        json!({
            "edition": edition,
            "kind": "physical",
            "fields": {"condition": "fine"},
            "location": upper,
        }),
    )
    .await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    created(
        &archive,
        &format!("/api/items/{copy}/loans"),
        json!({"borrower": "A. Reader", "loaned_at": "2026-12-01", "due_at": "2027-01-15"}),
    )
    .await;
    let edda = created(
        &archive,
        "/api/works",
        json!({"preferred_title": "Edda", "work_type": "monograph"}),
    )
    .await["id"]
        .as_i64()
        .unwrap();
    let (_, work) = call(&archive, "GET", &format!("/api/works/{decline}"), None).await;
    let author = work["contributions"][0]["agent"].as_i64().unwrap();
    Shelf {
        archive,
        decline,
        edda,
        edition,
        file,
        copy,
        study,
        upper,
        author,
    }
}

fn titles(page: &Value) -> Vec<&str> {
    page["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["title"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn the_shelf_lists_the_works_of_a_node_under_the_filters() {
    let shelf = shelf(Archive::new("").await).await;
    let decline = "Untergang des Abendlandes";
    let cases: Vec<(String, StatusCode, Vec<&str>)> = vec![
        (String::new(), StatusCode::OK, vec!["Edda", decline]),
        (
            "axis=subject&node=philosophy".into(),
            StatusCode::OK,
            vec![decline],
        ),
        (
            "axis=subject&unsorted=true".into(),
            StatusCode::OK,
            vec!["Edda"],
        ),
        (
            format!("axis=author&node={}", shelf.author),
            StatusCode::OK,
            vec![decline],
        ),
        (
            format!("axis=location&node={}", shelf.study),
            StatusCode::OK,
            vec![decline],
        ),
        (
            "holding=digital_and_physical&on_loan=true&condition=fine&reading=not_read".into(),
            StatusCode::OK,
            vec![decline],
        ),
        (
            "contributor=spengler&q=decline".into(),
            StatusCode::OK,
            vec![decline],
        ),
        (
            "sort=title&order=desc".into(),
            StatusCode::OK,
            vec![decline, "Edda"],
        ),
        ("holding=pdf".into(), StatusCode::OK, vec![]),
        (
            "axis=author&node=spengler".into(),
            StatusCode::BAD_REQUEST,
            vec![],
        ),
        ("node=philosophy".into(), StatusCode::BAD_REQUEST, vec![]),
        (
            "axis=form&unsorted=true".into(),
            StatusCode::BAD_REQUEST,
            vec![],
        ),
        ("holding=scroll".into(), StatusCode::BAD_REQUEST, vec![]),
    ];
    for (query, status, expected) in cases {
        let (found, page) = call(
            &shelf.archive,
            "GET",
            &format!("/api/library/works?{query}"),
            None,
        )
        .await;
        let listed = if found == StatusCode::OK {
            titles(&page)
        } else {
            vec![]
        };
        assert_eq!((found, listed), (status, expected), "{query}");
    }
    let (_, page) = call(&shelf.archive, "GET", "/api/library/works?q=decline", None).await;
    assert_eq!(
        page,
        json!({"total": 1, "entries": [{
            "id": shelf.decline,
            "title": decline,
            "author": "Oswald Spengler",
            "year": 1991,
            "form": "nonfiction",
            "cover": null,
            "badges": ["epub", "physical", "on_loan"],
        }]})
    );
}

#[tokio::test]
async fn each_axis_tree_counts_the_filtered_works_under_its_nodes() {
    let shelf = shelf(Archive::new("").await).await;
    let study = shelf.study.to_string();
    let count = |tree: &Value, id: &str| {
        tree["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|node| node["id"] == id)
            .map(|node| (node["count"].as_u64().unwrap(), node["parent"].clone()))
    };
    let (_, subjects) = call(&shelf.archive, "GET", "/api/library/tree/subject", None).await;
    let (_, every) = call(
        &shelf.archive,
        "GET",
        "/api/library/tree/subject?include_empty=true",
        None,
    )
    .await;
    let (_, physical) = call(
        &shelf.archive,
        "GET",
        "/api/library/tree/subject?holding=physical",
        None,
    )
    .await;
    let (_, authors) = call(&shelf.archive, "GET", "/api/library/tree/author", None).await;
    let (_, forms) = call(&shelf.archive, "GET", "/api/library/tree/form", None).await;
    let (_, locations) = call(&shelf.archive, "GET", "/api/library/tree/location", None).await;
    let (missing, _) = call(&shelf.archive, "GET", "/api/library/tree/shelf", None).await;
    assert_eq!(
        (
            count(&subjects, "philosophy"),
            count(&subjects, "history"),
            count(&every, "history"),
            subjects["unsorted"].clone(),
            physical["unsorted"].clone(),
            authors["nodes"].clone(),
            count(&forms, "nonfiction"),
            count(&locations, &study),
            count(&locations, &shelf.upper.to_string()),
            missing,
        ),
        (
            Some((1, Value::Null)),
            None,
            Some((0, Value::Null)),
            json!(1),
            json!(0),
            json!([{
                "id": shelf.author.to_string(),
                "label": "Spengler, Oswald",
                "parent": null,
                "count": 1,
            }]),
            Some((1, Value::Null)),
            Some((1, Value::Null)),
            Some((1, json!(study))),
            StatusCode::BAD_REQUEST,
        )
    );
}

#[tokio::test]
async fn the_work_page_shows_editions_items_shelves_loans_and_the_latest_koreader_position() {
    let shelf = shelf(Archive::new("").await).await;
    let pool = &shelf.archive.intake.pool;
    let (_, item) = call(
        &shelf.archive,
        "GET",
        &format!("/api/items/{}", shelf.file),
        None,
    )
    .await;
    let document = item["file"]["partial_md5"].as_str().unwrap().to_owned();
    let root = shelf.archive.root();
    let name = item["file"]["path"].as_str().unwrap();
    assert_eq!(partial_md5(&root.join(name)).unwrap(), document);
    let positions = [
        ("reader", &document, 0.25, 1_800_000_000),
        ("other", &document, 0.5, 1_800_000_600),
        ("reader", &"unrelated".to_owned(), 0.9, 1_800_001_000),
    ];
    for (user, document, percentage, timestamp) in positions {
        store::kosync::add_user(pool, user, "key").await.ok();
        let progress = Progress {
            document: document.clone(),
            progress: "/body/p[1]".into(),
            percentage,
            device: format!("{user}'s Kobo"),
            device_id: "A1".into(),
            timestamp,
        };
        store::kosync::put_progress(pool, user, &progress)
            .await
            .unwrap();
    }
    let (status, page) = call(
        &shelf.archive,
        "GET",
        &format!("/api/works/{}/page", shelf.decline),
        None,
    )
    .await;
    let edition = &page["editions"][0];
    let items = edition["items"].as_array().unwrap();
    let (file, copy) = (&items[0], &items[1]);
    let (missing, _) = call(&shelf.archive, "GET", "/api/works/999/page", None).await;
    assert_eq!(
        (status, missing, page["preferred_title"].clone()),
        (
            StatusCode::OK,
            StatusCode::NOT_FOUND,
            json!("Untergang des Abendlandes")
        )
    );
    assert_eq!(
        (
            page["subjects"][0]["key"].clone(),
            page["contributors"].clone(),
            edition["id"].clone(),
            file["id"].clone(),
            file["file"]["format"].clone(),
            file["progress"].clone(),
            copy["id"].clone(),
            copy["shelf"].clone(),
            copy["fields"].clone(),
            copy["loans"][0]["borrower"].clone(),
            copy["progress"].clone(),
        ),
        (
            json!("philosophy"),
            json!([{
                "agent": shelf.author,
                "role": "aut",
                "display_name": "Oswald Spengler",
                "sort_name": "Spengler, Oswald",
            }]),
            json!(shelf.edition),
            json!(shelf.file),
            json!("epub"),
            json!({"percentage": 0.5, "device": "other's Kobo", "timestamp": 1_800_000_600}),
            json!(shelf.copy),
            json!(["Study", "Shelf A"]),
            json!({"condition": "fine"}),
            json!("A. Reader"),
            Value::Null,
        )
    );
}

#[tokio::test]
async fn reading_status_is_set_and_reset_to_not_read_through_the_work_update_route() {
    let shelf = shelf(Archive::new("").await).await;
    let uri = format!("/api/works/{}", shelf.edda);
    let work = |reading: Option<Value>| {
        let mut work = json!({"preferred_title": "Edda", "work_type": "monograph"});
        if let Some(reading) = reading {
            work["reading"] = reading;
        }
        work
    };
    let not_read = json!({"status": "not_read", "started": null, "finished": null});
    let abandoned = json!({"status": "abandoned", "started": null, "finished": null});
    let cases = [
        (
            Some(json!({"status": "read", "started": "2026-11-01", "finished": "2026-12-24"})),
            StatusCode::OK,
        ),
        (Some(json!({"status": "abandoned"})), StatusCode::OK),
        (
            Some(json!({"status": "read", "started": "2026-12-24", "finished": "2026-11-01"})),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            Some(json!({"status": "not_read", "started": "2026-11-01"})),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            Some(json!({"status": "want"})),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (Some(Value::Null), StatusCode::UNPROCESSABLE_ENTITY),
        (None, StatusCode::OK),
    ];
    let mut stored = Vec::new();
    for (reading, expected) in cases {
        let (status, _) = call(&shelf.archive, "PUT", &uri, Some(work(reading.clone()))).await;
        let (_, read) = call(&shelf.archive, "GET", &uri, None).await;
        stored.push((status, read["reading"].clone()));
        assert_eq!(status, expected, "{reading:?}");
    }
    assert_eq!(
        stored,
        [
            (
                StatusCode::OK,
                json!({"status": "read", "started": "2026-11-01", "finished": "2026-12-24"})
            ),
            (StatusCode::OK, abandoned.clone()),
            (StatusCode::UNPROCESSABLE_ENTITY, abandoned.clone()),
            (StatusCode::UNPROCESSABLE_ENTITY, abandoned.clone()),
            (StatusCode::UNPROCESSABLE_ENTITY, abandoned.clone()),
            (StatusCode::UNPROCESSABLE_ENTITY, abandoned),
            (StatusCode::OK, not_read),
        ]
    );
    let (_, reading) = call(
        &shelf.archive,
        "GET",
        "/api/library/works?reading=not_read",
        None,
    )
    .await;
    assert_eq!(titles(&reading), ["Edda", "Untergang des Abendlandes"]);
}

#[tokio::test]
async fn open_launches_the_recorded_file_of_a_file_item_only() {
    let shelf = shelf(Archive::new("").await).await;
    let archive = &shelf.archive;
    let open = |item: &str| format!("/api/items/{item}/open");
    let (opened, _) = call(archive, "POST", &open(&shelf.file), None).await;
    let (physical, _) = call(archive, "POST", &open(&shelf.copy), None).await;
    let (unknown, _) = call(archive, "POST", &open("none"), None).await;
    let recorded = archive.opened.paths();
    let capture = Request::builder()
        .method("POST")
        .uri(open(&shelf.file))
        .header(header::HOST, CAPTURE)
        .body(Body::empty())
        .unwrap();
    let (on_capture, _, _) = send(archive.capture(), capture).await;
    for entry in std::fs::read_dir(archive.root()).unwrap() {
        let path = entry.unwrap().path();
        if path
            .extension()
            .is_some_and(|extension| extension == "epub")
        {
            std::fs::remove_file(path).unwrap();
        }
    }
    let (deleted, _) = call(archive, "POST", &open(&shelf.file), None).await;
    assert_eq!(
        (
            opened,
            physical,
            unknown,
            on_capture,
            deleted,
            recorded.len(),
            recorded[0].is_absolute(),
            recorded[0].parent() == Some(archive.root().as_path()),
            recorded[0].to_string_lossy().contains(&shelf.file),
        ),
        (
            StatusCode::NO_CONTENT,
            StatusCode::NOT_FOUND,
            StatusCode::NOT_FOUND,
            StatusCode::NOT_FOUND,
            StatusCode::NOT_FOUND,
            1,
            true,
            true,
            true,
        )
    );
}

#[tokio::test]
async fn a_download_is_served_as_an_attachment_with_the_file_name() {
    let shelf = shelf(Archive::new("").await).await;
    let (_, item) = call(
        &shelf.archive,
        "GET",
        &format!("/api/items/{}", shelf.file),
        None,
    )
    .await;
    let name = item["file"]["path"].as_str().unwrap().to_owned();
    let disposition = |query: &str| {
        let router = shelf.archive.ui();
        let uri = format!("/files/{}{query}", shelf.file);
        async move {
            let (status, headers, _) =
                send(router, request("GET", &uri).body(Body::empty()).unwrap()).await;
            let value = headers
                .get(header::CONTENT_DISPOSITION)
                .map(|value| value.to_str().unwrap().to_owned());
            (status, value)
        }
    };
    let served = disposition("").await;
    let downloaded = disposition("?download=1").await;
    let (_, attachment) = &downloaded;
    assert_eq!(
        (
            served,
            downloaded.0,
            attachment
                .as_deref()
                .is_some_and(|value| value.starts_with(&format!("attachment; filename=\"{name}\""))),
        ),
        ((StatusCode::OK, None), StatusCode::OK, true)
    );
}

#[tokio::test]
async fn a_cover_is_fetched_once_and_a_missing_one_is_not_found() {
    let archive = Archive::with_covers("").await;
    for (route, response) in [
        (
            "/covers/b/id/1-L.jpg",
            ResponseTemplate::new(200).set_body_bytes(JPEG),
        ),
        ("/covers/b/id/2-L.jpg", ResponseTemplate::new(404)),
    ] {
        Mock::given(path(route))
            .respond_with(response)
            .mount(&archive.server)
            .await;
    }
    let work = created(
        &archive,
        "/api/works",
        json!({"preferred_title": "Edda", "work_type": "monograph"}),
    )
    .await["id"]
        .clone();
    let base = archive.server.uri();
    let mut editions = Vec::new();
    for cover in [
        json!(format!("{base}/covers/b/id/1-L.jpg")),
        json!(format!("{base}/covers/b/id/2-L.jpg")),
        Value::Null,
    ] {
        let edition = created(
            &archive,
            "/api/editions",
            json!({"work": work, "title_proper": "Edda", "cover_url": cover}),
        )
        .await;
        editions.push(edition["id"].as_i64().unwrap());
    }
    let cover = |edition: i64| {
        let router = archive.ui();
        async move {
            let uri = format!("/api/editions/{edition}/cover");
            let (status, headers, body) =
                send(router, request("GET", &uri).body(Body::empty()).unwrap()).await;
            let kind = headers
                .get(header::CONTENT_TYPE)
                .map(|value| value.to_str().unwrap().to_owned());
            (status, kind, body.to_vec() == JPEG)
        }
    };
    let jpeg = (StatusCode::OK, Some("image/jpeg".to_owned()), true);
    let results = [
        cover(editions[0]).await,
        cover(editions[0]).await,
        cover(editions[1]).await,
        cover(editions[2]).await,
        cover(999).await,
    ];
    let fetched = archive.server.received_requests().await.unwrap().len();
    assert_eq!(
        (results[0].clone(), results[1].clone(), fetched),
        (jpeg.clone(), jpeg, 2)
    );
    assert!(
        results[2..]
            .iter()
            .all(|(status, _, _)| *status == StatusCode::NOT_FOUND)
    );
}

fn change(shelf: &Shelf, extra: &Value) -> Value {
    let mut change = json!({"works": [shelf.decline, shelf.edda]});
    change
        .as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    change
}

/// The form, the subject keys, and the copy's location and condition.
async fn state(shelf: &Shelf) -> (Value, Vec<Value>, Value, Value) {
    let archive = &shelf.archive;
    let (_, work) = call(
        archive,
        "GET",
        &format!("/api/works/{}", shelf.decline),
        None,
    )
    .await;
    let (_, copy) = call(archive, "GET", &format!("/api/items/{}", shelf.copy), None).await;
    let subjects = work["subjects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|subject| subject["key"].clone())
        .collect();
    (
        work["form"].clone(),
        subjects,
        copy["location"].clone(),
        copy["fields"]["condition"].clone(),
    )
}

#[tokio::test]
async fn a_bulk_change_is_previewed_applied_and_undone() {
    let shelf = shelf(Archive::new("").await).await;
    let archive = &shelf.archive;
    let before = state(&shelf).await;
    let body = change(
        &shelf,
        &json!({
            "form": "poetry",
            "location": shelf.study,
            "fields": {"condition": "good"},
            "subjects": {"add": ["history"], "remove": ["philosophy"]},
        }),
    );
    let (previewed, listed) = call(archive, "POST", "/api/bulk/preview", Some(body.clone())).await;
    let unchanged = state(&shelf).await;
    let (applied, changes) = call(archive, "POST", "/api/bulk/apply", Some(body)).await;
    let after = state(&shelf).await;
    let (_, last) = call(archive, "GET", "/api/bulk/last", None).await;
    let (undone, restored) = call(archive, "POST", "/api/bulk/undo", None).await;
    let reverted = state(&shelf).await;
    let (again, _) = call(archive, "POST", "/api/bulk/undo", None).await;
    let (forgotten, _) = call(archive, "GET", "/api/bulk/last", None).await;
    let lines: Vec<(Value, Value, Value, Value)> = listed
        .as_array()
        .unwrap()
        .iter()
        .map(|line| {
            (
                line["target"].clone(),
                line["field"].clone(),
                line["before"].clone(),
                line["after"].clone(),
            )
        })
        .collect();
    assert_eq!(
        (previewed, &unchanged, applied, listed == changes),
        (StatusCode::OK, &before, StatusCode::OK, true)
    );
    assert_eq!(
        lines,
        [
            (
                json!("work"),
                json!("form"),
                json!("nonfiction"),
                json!("poetry")
            ),
            (
                json!("work"),
                json!("subjects"),
                json!(["philosophy"]),
                json!(["history"])
            ),
            (json!("work"), json!("form"), Value::Null, json!("poetry")),
            (
                json!("work"),
                json!("subjects"),
                json!([]),
                json!(["history"])
            ),
            (
                json!("item"),
                json!("location"),
                json!(shelf.upper),
                json!(shelf.study)
            ),
            (
                json!("item"),
                json!("condition"),
                json!("fine"),
                json!("good")
            ),
        ]
    );
    assert_eq!(
        (
            after,
            last["rows"].clone(),
            undone,
            restored,
            reverted,
            again,
            forgotten,
        ),
        (
            (
                json!({"key": "poetry", "source": "manual"}),
                vec![json!("history")],
                json!(shelf.study),
                json!("good"),
            ),
            json!(3),
            StatusCode::OK,
            json!({"rows": 3}),
            before,
            StatusCode::NOT_FOUND,
            StatusCode::NOT_FOUND,
        )
    );
}

#[tokio::test]
async fn an_undo_after_a_later_edit_is_a_conflict_and_restores_nothing() {
    let shelf = shelf(Archive::new("").await).await;
    let archive = &shelf.archive;
    let body = change(
        &shelf,
        &json!({"form": "poetry", "fields": {"condition": "good"}}),
    );
    call(archive, "POST", "/api/bulk/apply", Some(body)).await;
    let (_, copy) = call(archive, "GET", &format!("/api/items/{}", shelf.copy), None).await;
    let edit = json!({
        "edition": shelf.edition,
        "kind": "physical",
        "fields": {"condition": "poor"},
        "location": copy["location"],
    });
    call(
        archive,
        "PUT",
        &format!("/api/items/{}", shelf.copy),
        Some(edit),
    )
    .await;
    let (status, _) = call(archive, "POST", "/api/bulk/undo", None).await;
    let after = state(&shelf).await;
    let (last, _) = call(archive, "GET", "/api/bulk/last", None).await;
    assert_eq!(
        (status, after.0, after.3, last),
        (
            StatusCode::CONFLICT,
            json!({"key": "poetry", "source": "manual"}),
            json!("poor"),
            StatusCode::OK,
        )
    );
}

#[tokio::test]
async fn invalid_bulk_changes_are_refused_and_change_nothing() {
    let shelf = shelf(Archive::new("").await).await;
    let archive = &shelf.archive;
    let before = state(&shelf).await;
    let cases = [
        (json!({"works": []}), StatusCode::UNPROCESSABLE_ENTITY),
        (json!({"works": [999]}), StatusCode::NOT_FOUND),
        (
            change(&shelf, &json!({"form": "scroll"})),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            change(&shelf, &json!({"subjects": {"add": ["alchemy"]}})),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            change(
                &shelf,
                &json!({"subjects": {"add": ["history"], "remove": ["history"]}}),
            ),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            change(&shelf, &json!({"fields": {"colour": "red"}})),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            change(&shelf, &json!({"fields": {"condition": "mint"}})),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            change(&shelf, &json!({"location": 999})),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
    ];
    for (body, expected) in cases {
        for route in ["/api/bulk/preview", "/api/bulk/apply"] {
            let (status, _) = call(archive, "POST", route, Some(body.clone())).await;
            assert_eq!(status, expected, "{route} {body}");
        }
    }
    let (last, _) = call(archive, "GET", "/api/bulk/last", None).await;
    assert_eq!((state(&shelf).await, last), (before, StatusCode::NOT_FOUND));
}

#[tokio::test]
async fn the_last_bulk_change_is_undone_after_a_restart() {
    let shelf = shelf(Archive::new("").await).await;
    let archive = &shelf.archive;
    let before = state(&shelf).await;
    call(
        archive,
        "POST",
        "/api/bulk/apply",
        Some(change(&shelf, &json!({"location": null}))),
    )
    .await;
    archive.intake.pool.close().await;
    let reopened = store::open(&archive.intake.config.archive.database, false)
        .await
        .unwrap();
    let restored = folio::bulk::undo(&reopened).await.unwrap();
    let location: Option<i64> =
        sqlx::query_scalar("SELECT location_id FROM item_location WHERE item_id = ?")
            .bind(&shelf.copy)
            .fetch_optional(&reopened)
            .await
            .unwrap();
    assert_eq!((restored, location), (1, before.2.as_i64()));
}

#[tokio::test]
async fn a_work_is_revised_through_the_drafts_of_the_review_editor() {
    let shelf = shelf(Archive::new("").await).await;
    let archive = &shelf.archive;
    let uri = format!("/api/works/{}/revision", shelf.decline);
    let (status, mut revision) = call(archive, "GET", &uri, None).await;
    let read = revision.clone();
    revision["work"]["preferred_title"] = json!("Der Untergang des Abendlandes");
    revision["work"]["subjects"] = json!(["history"]);
    revision["work"]["form"] = json!("essay");
    revision["editions"][0]["edition"]["subtitle"] = json!("Form and Actuality");
    revision["editions"][0]["items"][1]["item"]["notes"] = json!("Foxed");
    revision["editions"][0]["items"][1]["item"]["fields"] = json!({"condition": "good"});
    let (saved, page) = call(archive, "PUT", &uri, Some(revision.clone())).await;
    let (_, again) = call(archive, "GET", &uri, None).await;
    let (_, agents) = call(archive, "GET", "/api/agents", None).await;
    assert_eq!(
        (
            status,
            read["work"]["contributors"].clone(),
            read["work"]["subjects"].clone(),
            read["editions"][0]["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|item| item["item"]["kind"].clone())
                .collect::<Vec<_>>(),
            saved,
            page["preferred_title"].clone(),
            page["editions"][0]["items"][1]["notes"].clone(),
            again,
            agents["total"].clone(),
        ),
        (
            StatusCode::OK,
            json!([{
                "name": "Oswald Spengler",
                "role": "aut",
                "authorized_name": "Spengler, Oswald, 1880-1936",
                "lc_uri": null,
                "wikidata_id": null,
            }]),
            json!(["philosophy"]),
            vec![json!("file"), json!("physical")],
            StatusCode::OK,
            json!("Der Untergang des Abendlandes"),
            json!("Foxed"),
            revision,
            json!(1),
        )
    );
}

#[tokio::test]
async fn an_invalid_revision_is_refused_and_changes_nothing() {
    let shelf = shelf(Archive::new("").await).await;
    let archive = &shelf.archive;
    let uri = format!("/api/works/{}/revision", shelf.decline);
    let (_, read) = call(archive, "GET", &uri, None).await;
    let revised = |change: &dyn Fn(&mut Value)| {
        let mut revision = read.clone();
        change(&mut revision);
        revision
    };
    let cases = [
        revised(&|revision| revision["editions"][0]["id"] = json!(999)),
        revised(&|revision| {
            revision["editions"][0]["items"][0]["item"]["kind"] = json!("physical");
        }),
        revised(&|revision| revision["editions"][0]["items"][0]["id"] = json!("none")),
        revised(&|revision| {
            revision["editions"][0]["edition"]["part"] = json!({"designation": "v. 1"});
        }),
        revised(&|revision| revision["work"]["contributors"][0]["role"] = Value::Null),
        revised(&|revision| revision["work"]["contributors"][0]["role"] = json!("trl")),
        revised(&|revision| revision["work"]["form"] = json!("scroll")),
        revised(&|revision| revision["work"]["subjects"] = json!(["alchemy"])),
        revised(&|revision| revision["editions"][0]["edition"]["title_proper"] = json!(" ")),
        revised(&|revision| {
            revision["editions"][0]["items"][1]["item"]["fields"] = json!({"condition": "mint"});
        }),
    ];
    for revision in cases {
        let (status, _) = call(archive, "PUT", &uri, Some(revision.clone())).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{revision}");
    }
    let (missing, _) = call(
        archive,
        "PUT",
        "/api/works/999/revision",
        Some(read.clone()),
    )
    .await;
    let (_, after) = call(archive, "GET", &uri, None).await;
    assert_eq!((missing, after), (StatusCode::NOT_FOUND, read));
}
