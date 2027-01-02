use axum::body::Body;
use axum::http::{StatusCode, header};
use folio::core::model::agent::{Agent, AgentId};
use folio::core::model::contribution::Contribution;
use folio::core::model::edition::{Edition, Identifier, IdentifierScheme};
use folio::core::model::item::{AudioSummary, Item, ItemFile, ItemId, ItemKind};
use folio::core::model::role::Role;
use folio::core::model::subject::AssignmentSource;
use folio::core::model::work::{Form, Work, WorkType};
use folio::store::{self, agents, editions, items, subjects, works};
use serde_json::{Value, json};

use crate::support::{Archive, request, send};

/// Stores a work by `author` with the form and subject and one file edition per title, and
/// returns the agent and the items.
async fn seed(
    archive: &Archive,
    author: (&str, &str, &str),
    form: &str,
    subject: &str,
    titles: &[String],
) -> (AgentId, Vec<ItemId>) {
    let fields = &archive.intake.config.fields;
    let mut conn = store::acquire(&archive.intake.pool).await.unwrap();
    let agent = agents::create(
        &mut conn,
        &Agent {
            authorized_name: author.0.into(),
            display_name: author.1.into(),
            sort_name: author.2.into(),
            ..Agent::default()
        },
    )
    .await
    .unwrap();
    let work = Work {
        form: Some(Form {
            key: form.into(),
            source: AssignmentSource::Manual,
            evidence: None,
        }),
        contributions: vec![Contribution {
            agent,
            role: Role::Author,
        }],
        ..Work::new(titles[0].as_str(), WorkType::Monograph)
    };
    let work = works::create(&mut conn, fields, &work).await.unwrap();
    subjects::assign(&mut *conn, work, subject).await.unwrap();
    let mut created = Vec::new();
    for (index, title) in titles.iter().enumerate() {
        let edition = Edition {
            year: Some(1991),
            language: Some("eng".into()),
            identifiers: vec![Identifier {
                scheme: IdentifierScheme::Isbn13,
                value: format!("978019506{index:04}"),
            }],
            ..Edition::new(work, title)
        };
        let edition = editions::create(&mut conn, fields, &edition).await.unwrap();
        let item = Item {
            edition,
            part: None,
            kind: ItemKind::File,
            fields: serde_json::Map::new(),
            notes: None,
        };
        let item = items::create(&mut conn, fields, &item).await.unwrap();
        let file = ItemFile {
            path: format!("{title}.epub"),
            format: "epub".into(),
            byte_size: 1,
            sha256: format!("{title}-sha"),
            partial_md5: Some(format!("{title}-md5")),
            audio: None,
        };
        items::set_file(&mut *conn, &item, &file).await.unwrap();
        created.push(item);
    }
    (agent, created)
}

async fn catalogue() -> (Archive, AgentId, Vec<ItemId>) {
    let archive = Archive::new("").await;
    let titles: Vec<String> = (0..55).map(|index| format!("Decline {index:02}")).collect();
    let (spengler, items) = seed(
        &archive,
        (
            "Spengler, Oswald, 1880-1936",
            "Oswald Spengler",
            "Spengler, Oswald",
        ),
        "treatise",
        "history/civilizations",
        &titles,
    )
    .await;
    seed(
        &archive,
        ("Sturluson, Snorri", "Snorri Sturluson", "Sturluson, Snorri"),
        "poetry",
        "religion-myth/norse-germanic",
        &["Edda".to_owned()],
    )
    .await;
    (archive, spengler, items)
}

async fn feed(archive: &Archive, uri: &str) -> (StatusCode, Option<String>, Value) {
    let request = request("GET", uri).body(Body::empty()).unwrap();
    let (status, headers, body) = send(archive.ui(), request).await;
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .map(|value| value.to_str().unwrap().to_owned());
    let body = serde_json::from_slice(&body).unwrap_or(Value::Null);
    (status, content_type, body)
}

fn rels(feed: &Value) -> Vec<(String, String)> {
    feed["links"]
        .as_array()
        .unwrap()
        .iter()
        .map(|link| {
            (
                link["rel"].as_str().unwrap().to_owned(),
                link["href"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn titles(feed: &Value, collection: &str) -> Vec<String> {
    feed[collection]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            entry["title"]
                .as_str()
                .or_else(|| entry["metadata"]["title"].as_str())
                .unwrap()
                .to_owned()
        })
        .collect()
}

#[tokio::test]
async fn the_root_is_a_navigation_feed_with_a_search_template() {
    let (archive, _, _) = catalogue().await;
    let (status, content_type, root) = feed(&archive, "/opds").await;
    assert_eq!(
        (
            status,
            content_type.as_deref(),
            root["metadata"]["title"].clone(),
            rels(&root),
            root["links"][2]["templated"].clone(),
            titles(&root, "navigation"),
            root.get("publications"),
        ),
        (
            StatusCode::OK,
            Some("application/opds+json"),
            json!("folio"),
            vec![
                ("self".to_owned(), "/opds".to_owned()),
                ("start".to_owned(), "/opds".to_owned()),
                ("search".to_owned(), "/opds/search{?query}".to_owned()),
            ],
            json!(true),
            vec![
                "Recently added".to_owned(),
                "By subject".to_owned(),
                "By author".to_owned(),
                "By form".to_owned(),
            ],
            None,
        )
    );
}

#[tokio::test]
async fn publication_feeds_are_paged() {
    let (archive, _, _) = catalogue().await;
    let (_, _, first) = feed(&archive, "/opds/recent").await;
    let (_, _, second) = feed(&archive, "/opds/recent?page=2").await;
    let page = |feed: &Value| {
        (
            feed["metadata"]["numberOfItems"].clone(),
            feed["metadata"]["itemsPerPage"].clone(),
            feed["metadata"]["currentPage"].clone(),
            feed["publications"].as_array().unwrap().len(),
        )
    };
    assert_eq!(
        (page(&first), page(&second)),
        (
            (json!(56), json!(50), json!(1), 50),
            (json!(56), json!(50), json!(2), 6)
        )
    );
    assert_eq!(
        rels(&second)[3..].to_vec(),
        vec![
            ("first".to_owned(), "/opds/recent?page=1".to_owned()),
            ("previous".to_owned(), "/opds/recent?page=1".to_owned()),
            ("last".to_owned(), "/opds/recent?page=2".to_owned()),
        ]
    );
    assert!(rels(&first).contains(&("next".to_owned(), "/opds/recent?page=2".to_owned())));
}

#[tokio::test]
async fn a_publication_has_its_metadata_and_an_acquisition_link() {
    let (archive, spengler, items) = catalogue().await;
    let (_, _, found) = feed(&archive, "/opds/search?query=decline%2000").await;
    let publication = &found["publications"][0];
    let (_, _, by_author) = feed(&archive, &format!("/opds/authors/{}", spengler.0)).await;
    assert_eq!(
        (
            publication["metadata"].clone(),
            publication["links"].clone(),
            by_author["metadata"]["numberOfItems"].clone(),
        ),
        (
            json!({
                "@type": "http://schema.org/Book",
                "title": "Decline 00",
                "identifier": "urn:isbn:9780195060000",
                "language": "eng",
                "published": "1991",
                "modified": publication["metadata"]["modified"],
                "author": [{"name": "Oswald Spengler", "sortAs": "Spengler, Oswald"}],
            }),
            json!([{
                "href": format!("/files/{}", items[0].0),
                "rel": "http://opds-spec.org/acquisition/open-access",
                "type": "application/epub+zip",
                "title": "EPUB",
            }]),
            json!(55),
        )
    );
}

#[tokio::test]
async fn navigation_feeds_list_subjects_authors_and_forms() {
    let (archive, _, _) = catalogue().await;
    let (_, _, subjects) = feed(&archive, "/opds/subjects").await;
    let (_, _, history) = feed(&archive, "/opds/subjects/history").await;
    let (_, _, authors) = feed(&archive, "/opds/authors").await;
    let (_, _, forms) = feed(&archive, "/opds/forms").await;
    let (_, _, poetry) = feed(&archive, "/opds/forms/poetry").await;
    assert_eq!(
        (
            titles(&subjects, "navigation").len(),
            titles(&history, "navigation").len(),
            history["metadata"]["numberOfItems"].clone(),
            titles(&authors, "navigation"),
            titles(&forms, "navigation"),
            titles(&poetry, "publications"),
        ),
        (
            5,
            4,
            json!(55),
            vec!["Oswald Spengler".to_owned(), "Snorri Sturluson".to_owned()],
            vec!["Treatise".to_owned(), "Poetry".to_owned()],
            vec!["Edda".to_owned()],
        )
    );
}

#[tokio::test]
async fn unknown_feeds_are_not_found_and_an_empty_search_finds_nothing() {
    let (archive, _, _) = catalogue().await;
    for uri in [
        "/opds/subjects/none",
        "/opds/forms/none",
        "/opds/authors/999",
    ] {
        assert_eq!(feed(&archive, uri).await.0, StatusCode::NOT_FOUND, "{uri}");
    }
    let (status, _, empty) = feed(&archive, "/opds/search?query=%20").await;
    assert_eq!(
        (status, empty["publications"].clone()),
        (StatusCode::OK, json!([]))
    );
}

#[tokio::test]
async fn a_publication_with_a_cover_lists_it_as_an_image() {
    let (archive, _, items) = catalogue().await;
    let mut conn = store::acquire(&archive.intake.pool).await.unwrap();
    let item = items::get(&mut conn, &items[0]).await.unwrap().unwrap();
    let id = item.item.edition;
    let mut edition = editions::get(&mut conn, id).await.unwrap().unwrap();
    edition.cover_url = Some("https://covers.test/b/id/121686-L.jpg".into());
    editions::update(&mut conn, &archive.intake.config.fields, id, &edition)
        .await
        .unwrap();
    drop(conn);
    let (_, _, found) = feed(&archive, "/opds/search?query=decline%2000").await;
    let (_, _, other) = feed(&archive, "/opds/search?query=edda").await;
    assert_eq!(
        (
            found["publications"][0]["images"].clone(),
            other["publications"][0].get("images"),
        ),
        (
            json!([{"href": "https://covers.test/b/id/121686-L.jpg", "type": "image/jpeg"}]),
            None,
        )
    );
}

#[tokio::test]
async fn links_are_under_a_valid_forwarded_prefix_only() {
    let (archive, _, items) = catalogue().await;
    let cases = [
        (None, ""),
        (Some("/folio"), "/folio"),
        (Some("/apps/folio"), "/apps/folio"),
        (Some("/folio/../x"), ""),
        (Some("https://evil.example"), ""),
    ];
    for (header, prefix) in cases {
        let forwarded = |uri: &str| {
            let request = request("GET", uri);
            let request = match header {
                Some(value) => request.header("x-forwarded-prefix", value),
                None => request,
            };
            request.body(Body::empty()).unwrap()
        };
        let (_, _, root) = send(archive.ui(), forwarded("/opds")).await;
        let (_, _, found) = send(archive.ui(), forwarded("/opds/search?query=decline%2000")).await;
        let (root, found): (Value, Value) = (
            serde_json::from_slice(&root).unwrap(),
            serde_json::from_slice(&found).unwrap(),
        );
        assert_eq!(
            (
                rels(&root),
                root["navigation"][0]["href"].clone(),
                found["publications"][0]["links"][0]["href"].clone(),
                found["links"][0]["href"].clone(),
            ),
            (
                vec![
                    ("self".to_owned(), format!("{prefix}/opds")),
                    ("start".to_owned(), format!("{prefix}/opds")),
                    (
                        "search".to_owned(),
                        format!("{prefix}/opds/search{{?query}}")
                    ),
                ],
                json!(format!("{prefix}/opds/recent")),
                json!(format!("{prefix}/files/{}", items[0].0)),
                json!(format!("{prefix}/opds/search?query=decline%2000&page=1")),
            ),
            "{header:?}"
        );
    }
}

#[tokio::test]
async fn audiobooks_are_left_out_of_the_catalogue() {
    let archive = Archive::new("").await;
    let (_, edda) = seed(
        &archive,
        ("Sturluson, Snorri", "Snorri Sturluson", "Sturluson, Snorri"),
        "poetry",
        "religion-myth/norse-germanic",
        &["Edda".to_owned()],
    )
    .await;
    let mut conn = store::acquire(&archive.intake.pool).await.unwrap();
    let edition = items::get(&mut conn, &edda[0])
        .await
        .unwrap()
        .unwrap()
        .item
        .edition;
    let fields = &archive.intake.config.fields;
    let item = Item {
        edition,
        part: None,
        kind: ItemKind::File,
        fields: serde_json::Map::new(),
        notes: None,
    };
    let audiobook = items::create(&mut conn, fields, &item).await.unwrap();
    let file = ItemFile {
        path: "Edda read aloud".into(),
        format: "audiobook".into(),
        byte_size: 1,
        sha256: "audiobook-sha".into(),
        partial_md5: None,
        audio: Some(AudioSummary {
            tracks: 2,
            duration_seconds: 60,
        }),
    };
    items::set_file(&mut *conn, &audiobook, &file)
        .await
        .unwrap();
    let odyssey = works::create(&mut conn, fields, &Work::new("Odyssey", WorkType::Audio))
        .await
        .unwrap();
    let edition = editions::create(&mut conn, fields, &Edition::new(odyssey, "The Odyssey"))
        .await
        .unwrap();
    let only = items::create(&mut conn, fields, &Item { edition, ..item })
        .await
        .unwrap();
    let file = ItemFile {
        path: "The Odyssey".into(),
        sha256: "odyssey-sha".into(),
        ..file
    };
    items::set_file(&mut *conn, &only, &file).await.unwrap();
    drop(conn);
    let (_, _, recent) = feed(&archive, "/opds/recent").await;
    let links: Vec<String> = recent["publications"][0]["links"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|link| link["href"].as_str().map(ToOwned::to_owned))
        .filter(|href| href.starts_with("/files/"))
        .collect();
    assert_eq!(
        (titles(&recent, "publications"), links),
        (
            vec!["Edda".to_owned()],
            vec![format!("/files/{}", edda[0].0)]
        )
    );
}
