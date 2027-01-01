use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::support::{Archive, call};

/// Sends the request and returns its status and JSON body.
async fn send_json(archive: &Archive, method: &str, uri: &str, body: Value) -> (StatusCode, Value) {
    call(archive, method, uri, Some(body)).await
}

/// Creates the resource at `uri` and returns the created view, which must be stored.
async fn created(archive: &Archive, uri: &str, body: Value) -> Value {
    let (status, view) = send_json(archive, "POST", uri, body).await;
    assert_eq!(status, StatusCode::CREATED, "{uri}: {view}");
    view
}

/// The object `base` with the members of `extra` added or replaced.
fn with(mut base: Value, extra: Value) -> Value {
    if let (Some(base), Value::Object(extra)) = (base.as_object_mut(), extra) {
        base.extend(extra);
    }
    base
}

fn agent(name: &str) -> Value {
    json!({
        "authorized_name": name,
        "display_name": name,
        "sort_name": name,
    })
}

fn work(title: &str, author: &Value) -> Value {
    json!({
        "preferred_title": title,
        "work_type": "monograph",
        "contributions": [{"agent": author["id"], "role": "aut"}],
    })
}

fn titles(page: &Value, key: &str) -> Vec<String> {
    page["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry[key].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn works_are_created_read_updated_listed_and_deleted() {
    let archive = Archive::new("").await;
    let spengler = created(
        &archive,
        "/api/agents",
        agent("Spengler, Oswald, 1880-1936"),
    )
    .await;
    let orwell = created(&archive, "/api/agents", agent("Orwell, George, 1903-1950")).await;
    let decline = created(
        &archive,
        "/api/works",
        with(
            work("Untergang des Abendlandes", &spengler),
            json!({
                "form": {"key": "treatise", "source": "manual"},
                "titles": [{"title": "Decline of the West", "language": "eng"}],
            }),
        ),
    )
    .await;
    for title in ["Animal Farm", "Burmese Days", "Coming Up for Air"] {
        created(&archive, "/api/works", work(title, &orwell)).await;
    }
    let id = decline["id"].as_i64().unwrap();
    let uri = format!("/api/works/{id}");
    let (read_status, read) = call(&archive, "GET", &uri, None).await;
    let (update_status, updated) = send_json(
        &archive,
        "PUT",
        &uri,
        json!({
            "preferred_title": "Untergang des Abendlandes",
            "work_type": "monograph",
            "first_published": "1918-1922",
            "contributions": [{"agent": spengler["id"], "role": "aut"}],
        }),
    )
    .await;
    let (_, searched) = call(&archive, "GET", "/api/works?q=orwell&limit=2", None).await;
    let (_, second_page) = call(
        &archive,
        "GET",
        "/api/works?q=orwell&offset=2&limit=2",
        None,
    )
    .await;
    let (_, everything) = call(&archive, "GET", "/api/works", None).await;
    let (_, nothing) = call(&archive, "GET", "/api/works?q=%20%2A", None).await;
    let (delete_status, _) = call(&archive, "DELETE", &uri, None).await;
    let (gone, _) = call(&archive, "GET", &uri, None).await;
    assert_eq!(
        (
            (
                read_status,
                read["titles"].clone(),
                read["form"].clone(),
                update_status,
                updated["first_published"].clone(),
                updated["titles"].clone(),
            ),
            (
                searched["total"].clone(),
                titles(&searched, "preferred_title"),
                titles(&second_page, "preferred_title"),
                everything["total"].clone(),
                nothing["total"].clone(),
                delete_status,
                gone,
            ),
        ),
        (
            (
                StatusCode::OK,
                json!([{"title": "Decline of the West", "language": "eng"}]),
                json!({"key": "treatise", "source": "manual"}),
                StatusCode::OK,
                json!("1918-1922"),
                json!([]),
            ),
            (
                json!(3),
                vec!["Animal Farm".to_owned(), "Burmese Days".to_owned()],
                vec!["Coming Up for Air".to_owned()],
                json!(4),
                json!(0),
                StatusCode::NO_CONTENT,
                StatusCode::NOT_FOUND,
            ),
        )
    );
}

#[tokio::test]
async fn invalid_catalogue_writes_are_refused() {
    let archive = Archive::new("").await;
    let author = created(&archive, "/api/agents", agent("Homer")).await;
    let iliad = created(&archive, "/api/works", work("Iliad", &author)).await;
    let edition = |role: &str, fields: Value| {
        json!({
            "work": iliad["id"],
            "title_proper": "The Iliad",
            "contributions": [{"agent": author["id"], "role": role}],
            "fields": fields,
        })
    };
    let work_with = |extra: Value| with(work("Odyssey", &author), extra);
    let cases = [
        (
            "POST",
            "/api/works".to_owned(),
            work_with(json!({"contributions": [{"agent": author["id"], "role": "trl"}]})),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            "POST",
            "/api/works".to_owned(),
            work_with(json!({"form": {"key": "sonnet", "source": "manual"}})),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            "POST",
            "/api/works".to_owned(),
            work_with(json!({"fields": {"condition": "fine"}})),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            "POST",
            "/api/works".to_owned(),
            work_with(json!({"contributions": [{"agent": 999, "role": "aut"}]})),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            "PUT",
            format!("/api/works/{}", iliad["id"]),
            work_with(json!({"contributions": [{"agent": author["id"], "role": "edt"}]})),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            "PUT",
            "/api/works/999".to_owned(),
            work("Odyssey", &author),
            StatusCode::NOT_FOUND,
        ),
        (
            "POST",
            "/api/editions".to_owned(),
            edition("aut", json!({})),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            "POST",
            "/api/editions".to_owned(),
            edition("trl", json!({"printing": 2})),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            "POST",
            "/api/editions".to_owned(),
            json!({"work": 999, "title_proper": "The Iliad"}),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            "POST",
            "/api/agents".to_owned(),
            json!({"display_name": "Homer"}),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
    ];
    for (method, uri, body, expected) in cases {
        let (status, _) = send_json(&archive, method, &uri, body.clone()).await;
        assert_eq!(status, expected, "{method} {uri} {body}");
    }
    let (_, works) = call(&archive, "GET", "/api/works", None).await;
    let (_, editions) = call(&archive, "GET", "/api/editions", None).await;
    assert_eq!(
        (works["total"].clone(), editions["total"].clone()),
        (json!(1), json!(0))
    );
}

#[tokio::test]
async fn editions_carry_identifiers_contributions_classifications_and_parts() {
    let archive = Archive::new("").await;
    let author = created(&archive, "/api/agents", agent("Spengler, Oswald")).await;
    let translator = created(&archive, "/api/agents", agent("Atkinson, Charles Francis")).await;
    let decline = created(
        &archive,
        "/api/works",
        work("Untergang des Abendlandes", &author),
    )
    .await;
    let body = json!({
        "work": decline["id"],
        "title_proper": "The decline of the West",
        "non_filing": 4,
        "language": "eng",
        "year": 1926,
        "identifiers": [{"scheme": "lccn", "value": "26009486"}],
        "contributions": [{"agent": translator["id"], "role": "trl"}],
        "classifications": [{"scheme": "lcc", "value": "CB83 .S63", "source": "loc"}],
    });
    let edition = created(&archive, "/api/editions", body.clone()).await;
    let id = edition["id"].as_i64().unwrap();
    let uri = format!("/api/editions/{id}");
    created(
        &archive,
        &format!("{uri}/parts"),
        json!({"designation": "v. 1", "title": "Form and actuality"}),
    )
    .await;
    let with_parts = created(
        &archive,
        &format!("{uri}/parts"),
        json!({"designation": "v. 2"}),
    )
    .await;
    let mut revised = body.clone();
    revised["identifiers"] = json!([{"scheme": "isbn13", "value": "9780195066340"}]);
    let (update_status, updated) = send_json(&archive, "PUT", &uri, revised).await;
    let second_part = with_parts["parts"][1]["id"].as_i64().unwrap();
    let (remove_status, _) = call(
        &archive,
        "DELETE",
        &format!("{uri}/parts/{second_part}"),
        None,
    )
    .await;
    let (missing_part, _) = call(&archive, "DELETE", &format!("{uri}/parts/999"), None).await;
    let (_, after) = call(&archive, "GET", &uri, None).await;
    let (_, found) = call(&archive, "GET", "/api/editions?q=spengler", None).await;
    let (_, unmatched) = call(&archive, "GET", "/api/editions?q=orwell", None).await;
    assert_eq!(
        (
            edition["contributions"].clone(),
            edition["classifications"][0]["value"].clone(),
            with_parts["parts"].as_array().map(Vec::len),
            update_status,
            updated["identifiers"].clone(),
            updated["parts"].as_array().map(Vec::len),
            remove_status,
            missing_part,
            after["parts"][0]["designation"].clone(),
            after["parts"].as_array().map(Vec::len),
            titles(&found, "title_proper"),
            unmatched["total"].clone(),
        ),
        (
            json!([{"agent": translator["id"], "role": "trl"}]),
            json!("CB83 .S63"),
            Some(2),
            StatusCode::OK,
            json!([{"scheme": "isbn13", "value": "9780195066340"}]),
            Some(2),
            StatusCode::NO_CONTENT,
            StatusCode::NOT_FOUND,
            json!("v. 1"),
            Some(1),
            vec!["The decline of the West".to_owned()],
            json!(0),
        )
    );
}

#[tokio::test]
async fn editions_are_listed_by_their_filing_title_in_pages() {
    let archive = Archive::new("").await;
    let author = created(&archive, "/api/agents", agent("Anon")).await;
    let work = created(&archive, "/api/works", work("Collected", &author)).await;
    for (title, non_filing) in [("The Zoo", 4), ("Apples", 0), ("A Mountain", 2)] {
        created(
            &archive,
            "/api/editions",
            json!({"work": work["id"], "title_proper": title, "non_filing": non_filing}),
        )
        .await;
    }
    let (_, first) = call(&archive, "GET", "/api/editions?limit=2", None).await;
    let (_, second) = call(&archive, "GET", "/api/editions?offset=2&limit=2", None).await;
    assert_eq!(
        (
            first["total"].clone(),
            titles(&first, "title_proper"),
            titles(&second, "title_proper"),
        ),
        (
            json!(3),
            vec!["Apples".to_owned(), "A Mountain".to_owned()],
            vec!["The Zoo".to_owned()],
        )
    );
}

#[tokio::test]
async fn deletes_that_a_reference_blocks_are_conflicts() {
    let archive = Archive::new("").await;
    let author = created(&archive, "/api/agents", agent("Homer")).await;
    let iliad = created(&archive, "/api/works", work("Iliad", &author)).await;
    let edition = created(
        &archive,
        "/api/editions",
        json!({"work": iliad["id"], "title_proper": "The Iliad"}),
    )
    .await;
    let room = created(&archive, "/api/locations", json!({"name": "Study"})).await;
    let shelf = created(
        &archive,
        "/api/locations",
        json!({"name": "Shelf 1", "parent": room["id"]}),
    )
    .await;
    let item = created(
        &archive,
        "/api/items",
        json!({"edition": edition["id"], "kind": "physical", "location": shelf["id"]}),
    )
    .await;
    let blocked = [
        format!("/api/agents/{}", author["id"]),
        format!("/api/works/{}", iliad["id"]),
        format!("/api/editions/{}", edition["id"]),
        format!("/api/locations/{}", room["id"]),
        format!("/api/locations/{}", shelf["id"]),
    ];
    for uri in &blocked {
        let (status, _) = call(&archive, "DELETE", uri, None).await;
        assert_eq!(status, StatusCode::CONFLICT, "{uri}");
    }
    let item_uri = format!("/api/items/{}", item["id"].as_str().unwrap());
    let (item_deleted, _) = call(&archive, "DELETE", &item_uri, None).await;
    let (item_again, _) = call(&archive, "DELETE", &item_uri, None).await;
    assert_eq!(
        (item_deleted, item_again),
        (StatusCode::NO_CONTENT, StatusCode::NOT_FOUND)
    );
    for uri in blocked
        .iter()
        .rev()
        .skip(2)
        .chain(blocked.iter().rev().take(2))
    {
        let (status, _) = call(&archive, "DELETE", uri, None).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{uri}");
    }
}

/// A shelved physical copy of Animal Farm and an unshelved copy of the Iliad, stored through the
/// API; returns the Animal Farm edition and item and the shelf.
async fn shelved_item(archive: &Archive) -> (Value, Value, Value) {
    let author = created(archive, "/api/agents", agent("Orwell, George")).await;
    let farm = created(archive, "/api/works", work("Animal Farm", &author)).await;
    let other = created(archive, "/api/works", work("Iliad", &author)).await;
    let edition = |work: &Value, title: &str| json!({"work": work["id"], "title_proper": title});
    let farm_edition = created(archive, "/api/editions", edition(&farm, "Animal farm")).await;
    let iliad_edition = created(archive, "/api/editions", edition(&other, "The Iliad")).await;
    let shelf = created(archive, "/api/locations", json!({"name": "Shelf"})).await;
    let item = created(
        archive,
        "/api/items",
        json!({
            "edition": farm_edition["id"],
            "kind": "physical",
            "fields": {"condition": "fine", "signed": true},
            "notes": "Foxing",
            "location": shelf["id"],
        }),
    )
    .await;
    created(
        archive,
        "/api/items",
        json!({"edition": iliad_edition["id"], "kind": "physical"}),
    )
    .await;
    (farm_edition, item, shelf)
}

#[tokio::test]
async fn items_carry_their_user_fields_and_location() {
    let archive = Archive::new("").await;
    let (edition, item, shelf) = shelved_item(&archive).await;
    let id = item["id"].as_str().unwrap();
    let uri = format!("/api/items/{id}");
    let body = |extra: Value| with(json!({"edition": edition["id"], "kind": "physical"}), extra);
    let (update_status, updated) = send_json(
        &archive,
        "PUT",
        &uri,
        body(json!({"fields": {"binding": "sewn"}})),
    )
    .await;
    let invalid = [
        (
            "PUT",
            uri.as_str(),
            body(json!({"fields": {"condition": "mint"}})),
        ),
        (
            "POST",
            "/api/items",
            body(json!({"kind": "file", "fields": {"signed": true}})),
        ),
        ("POST", "/api/items", body(json!({"location": 999}))),
        (
            "POST",
            "/api/items",
            json!({"edition": 999, "kind": "physical"}),
        ),
    ];
    for (method, uri, body) in invalid {
        let (status, _) = send_json(&archive, method, uri, body.clone()).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{method} {uri} {body}"
        );
    }
    let (_, found) = call(&archive, "GET", "/api/items?q=animal", None).await;
    let (_, paged) = call(&archive, "GET", "/api/items?offset=1&limit=1", None).await;
    let (_, read) = call(&archive, "GET", &uri, None).await;
    let (missing, _) = call(&archive, "GET", "/api/items/zzzzzz", None).await;
    assert_eq!(
        (
            (
                item["fields"].clone(),
                item["location"].clone(),
                item["notes"].clone(),
                update_status,
                updated["fields"].clone(),
                updated["location"].clone(),
            ),
            (
                found["total"].clone(),
                found["entries"][0]["id"].clone(),
                paged["total"].clone(),
                paged["entries"][0]["id"] == item["id"],
                read["file"].clone(),
                missing,
            ),
        ),
        (
            (
                json!({"condition": "fine", "signed": true}),
                shelf["id"].clone(),
                json!("Foxing"),
                StatusCode::OK,
                json!({"binding": "sewn"}),
                Value::Null,
            ),
            (
                json!(1),
                json!(id),
                json!(2),
                false,
                Value::Null,
                StatusCode::NOT_FOUND
            ),
        )
    );
}

#[tokio::test]
async fn an_item_is_lent_and_returned_once_at_a_time() {
    let archive = Archive::new("").await;
    let (_, item, _) = shelved_item(&archive).await;
    let loans = format!("/api/items/{}/loans", item["id"].as_str().unwrap());
    let lent = created(
        &archive,
        &loans,
        json!({"borrower": "A. Reader", "loaned_at": "2026-01-01", "due_at": "2026-02-01"}),
    )
    .await;
    let (second_loan, _) = send_json(
        &archive,
        "POST",
        &loans,
        json!({"borrower": "B. Reader", "loaned_at": "2026-01-02"}),
    )
    .await;
    let loan = lent["loans"][0]["id"].as_i64().unwrap();
    let close = format!("/api/loans/{loan}/return");
    let returned = |date: &str| json!({"returned_at": date});
    let (early, _) = send_json(&archive, "POST", &close, returned("2025-12-31")).await;
    let (closed_status, closed) = send_json(&archive, "POST", &close, returned("2026-01-15")).await;
    let (closed_again, _) = send_json(&archive, "POST", &close, returned("2026-01-16")).await;
    let (missing_item, _) = send_json(
        &archive,
        "POST",
        "/api/items/zzzzzz/loans",
        json!({"borrower": "C", "loaned_at": "2026-01-01"}),
    )
    .await;
    assert_eq!(
        (
            lent["loans"][0]["due_at"].clone(),
            second_loan,
            early,
            closed_status,
            closed["returned_at"].clone(),
            closed_again,
            missing_item,
        ),
        (
            json!("2026-02-01"),
            StatusCode::CONFLICT,
            StatusCode::UNPROCESSABLE_ENTITY,
            StatusCode::OK,
            json!("2026-01-15"),
            StatusCode::NOT_FOUND,
            StatusCode::NOT_FOUND,
        )
    );
}

const TWAIN_URI: &str = "http://id.loc.gov/authorities/names/n79021164";

/// Mark Twain with an alias and a work, and Samuel Clemens, stored through the API.
async fn twain_and_clemens(archive: &Archive) -> (Value, Value) {
    let twain = created(
        archive,
        "/api/agents",
        with(
            agent("Twain, Mark, 1835-1910"),
            json!({"lc_uri": TWAIN_URI, "aliases": ["Twain, M."]}),
        ),
    )
    .await;
    let clemens = created(
        archive,
        "/api/agents",
        agent("Clemens, Samuel Langhorne, 1835-1910"),
    )
    .await;
    created(archive, "/api/works", work("Tom Sawyer", &twain)).await;
    (twain, clemens)
}

#[tokio::test]
async fn agents_are_created_updated_listed_and_deleted() {
    let archive = Archive::new("").await;
    let (twain, clemens) = twain_and_clemens(&archive).await;
    let orwell = created(&archive, "/api/agents", agent("Orwell, George, 1903-1950")).await;
    let (duplicate, _) = send_json(
        &archive,
        "POST",
        "/api/agents",
        with(agent("Twain, Mark"), json!({"lc_uri": TWAIN_URI})),
    )
    .await;
    let (update_status, updated) = send_json(
        &archive,
        "PUT",
        &format!("/api/agents/{}", orwell["id"]),
        with(
            agent("Orwell, George, 1903-1950"),
            json!({"aliases": ["Blair, Eric Arthur"]}),
        ),
    )
    .await;
    let (_, searched) = call(&archive, "GET", "/api/agents?q=twain", None).await;
    let (_, first) = call(&archive, "GET", "/api/agents?limit=2", None).await;
    let (_, rest) = call(&archive, "GET", "/api/agents?offset=2", None).await;
    let clemens_uri = format!("/api/agents/{}", clemens["id"]);
    let (in_use, _) = call(
        &archive,
        "DELETE",
        &format!("/api/agents/{}", twain["id"]),
        None,
    )
    .await;
    let (deleted, _) = call(&archive, "DELETE", &clemens_uri, None).await;
    let (missing, _) = call(&archive, "GET", &clemens_uri, None).await;
    assert_eq!(
        (
            (
                twain["aliases"].clone(),
                duplicate,
                update_status,
                updated["aliases"].clone(),
                titles(&searched, "authorized_name"),
            ),
            (
                first["total"].clone(),
                titles(&first, "sort_name"),
                titles(&rest, "sort_name"),
                in_use,
                deleted,
                missing,
            ),
        ),
        (
            (
                json!(["Twain, M."]),
                StatusCode::CONFLICT,
                StatusCode::OK,
                json!(["Blair, Eric Arthur"]),
                vec!["Twain, Mark, 1835-1910".to_owned()],
            ),
            (
                json!(3),
                vec![
                    "Clemens, Samuel Langhorne, 1835-1910".to_owned(),
                    "Orwell, George, 1903-1950".to_owned(),
                ],
                vec!["Twain, Mark, 1835-1910".to_owned()],
                StatusCode::CONFLICT,
                StatusCode::NO_CONTENT,
                StatusCode::NOT_FOUND,
            ),
        )
    );
}

#[tokio::test]
async fn agents_are_linked_as_identities_of_one_person() {
    let archive = Archive::new("").await;
    let (twain, clemens) = twain_and_clemens(&archive).await;
    let (id, other) = (twain["id"].clone(), clemens["id"].clone());
    let links = |from: &Value, to: &Value| format!("/api/agents/{from}/links/{to}");
    let (linked_status, linked) = call(&archive, "PUT", &links(&id, &other), None).await;
    let (_, from_other) = call(&archive, "GET", &format!("/api/agents/{other}"), None).await;
    let (self_link, _) = call(&archive, "PUT", &links(&id, &id), None).await;
    let (missing_link, _) = call(&archive, "PUT", &links(&id, &json!(999)), None).await;
    let (_, unlinked) = call(&archive, "DELETE", &links(&other, &id), None).await;
    assert_eq!(
        (
            linked_status,
            linked["links"].clone(),
            from_other["links"].clone(),
            self_link,
            missing_link,
            unlinked["links"].clone(),
        ),
        (
            StatusCode::OK,
            json!([other]),
            json!([id]),
            StatusCode::UNPROCESSABLE_ENTITY,
            StatusCode::NOT_FOUND,
            json!([]),
        )
    );
}

#[tokio::test]
async fn locations_form_a_tree_without_cycles() {
    let archive = Archive::new("").await;
    let room = created(&archive, "/api/locations", json!({"name": "Study"})).await;
    let case = created(
        &archive,
        "/api/locations",
        json!({"name": "Bookcase", "parent": room["id"]}),
    )
    .await;
    let shelf = created(
        &archive,
        "/api/locations",
        json!({"name": "Shelf 1", "parent": case["id"]}),
    )
    .await;
    let room_uri = format!("/api/locations/{}", room["id"]);
    let (cycle, _) = send_json(
        &archive,
        "PUT",
        &room_uri,
        json!({"name": "Study", "parent": shelf["id"]}),
    )
    .await;
    let (own_parent, _) = send_json(
        &archive,
        "PUT",
        &room_uri,
        json!({"name": "Study", "parent": room["id"]}),
    )
    .await;
    let (duplicate, _) = send_json(
        &archive,
        "POST",
        "/api/locations",
        json!({"name": "Bookcase", "parent": room["id"]}),
    )
    .await;
    let (missing_parent, _) = send_json(
        &archive,
        "POST",
        "/api/locations",
        json!({"name": "Attic", "parent": 999}),
    )
    .await;
    let (moved_status, moved) = send_json(
        &archive,
        "PUT",
        &format!("/api/locations/{}", shelf["id"]),
        json!({"name": "Top shelf", "parent": room["id"]}),
    )
    .await;
    let (missing_update, _) = send_json(
        &archive,
        "PUT",
        "/api/locations/999",
        json!({"name": "Attic"}),
    )
    .await;
    let (_, read) = call(
        &archive,
        "GET",
        &format!("/api/locations/{}", shelf["id"]),
        None,
    )
    .await;
    let (missing, _) = call(&archive, "GET", "/api/locations/999", None).await;
    let (_, tree) = call(&archive, "GET", "/api/locations", None).await;
    assert_eq!(
        (
            cycle,
            own_parent,
            duplicate,
            missing_parent,
            moved_status,
            moved["name"].clone(),
            missing_update,
            read["parent"].clone(),
            missing,
            tree,
        ),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            StatusCode::UNPROCESSABLE_ENTITY,
            StatusCode::CONFLICT,
            StatusCode::UNPROCESSABLE_ENTITY,
            StatusCode::OK,
            json!("Top shelf"),
            StatusCode::NOT_FOUND,
            room["id"].clone(),
            StatusCode::NOT_FOUND,
            json!([
                {"id": room["id"], "parent": null, "name": "Study"},
                {"id": case["id"], "parent": room["id"], "name": "Bookcase"},
                {"id": shelf["id"], "parent": room["id"], "name": "Top shelf"},
            ]),
        )
    );
}

/// The key and source of each subject of a work view.
fn subjects(view: &Value) -> Vec<(String, String)> {
    view["subjects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|subject| {
            (
                subject["key"].as_str().unwrap().to_owned(),
                subject["source"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[tokio::test]
async fn manual_subjects_are_set_beside_the_subjects_that_the_rules_assign() {
    let archive = Archive::new("").await;
    let author = created(
        &archive,
        "/api/agents",
        agent("Spengler, Oswald, 1880-1936"),
    )
    .await;
    let work = created(&archive, "/api/works", work("Decline", &author)).await;
    created(
        &archive,
        "/api/editions",
        json!({
            "work": work["id"],
            "title_proper": "The Decline of the West",
            "classifications": [{"scheme": "lcc", "value": "CB83 .S63", "source": "loc"}],
        }),
    )
    .await;
    let uri = format!("/api/works/{}/subjects", work["id"]);
    let set = |keys: Value| send_json(&archive, "PUT", &uri, json!({ "keys": keys }));
    let (status, manual) = set(json!(["religion-myth"])).await;
    let (_, read) = call(&archive, "GET", &format!("/api/works/{}", work["id"]), None).await;
    let (_, taken_over) = set(json!(["philosophy/history-culture"])).await;
    let (_, cleared) = set(json!([])).await;
    let (unknown, _) = set(json!(["sonnets"])).await;
    let (missing, _) = send_json(
        &archive,
        "PUT",
        "/api/works/999/subjects",
        json!({"keys": []}),
    )
    .await;
    let pair = |key: &str, source: &str| (key.to_owned(), source.to_owned());
    assert_eq!(
        (
            status,
            subjects(&manual),
            read["subjects"][0]["label"].clone(),
            subjects(&taken_over),
            subjects(&cleared),
            unknown,
            missing,
        ),
        (
            StatusCode::OK,
            vec![
                pair("philosophy/history-culture", "rule"),
                pair("history", "rule"),
                pair("history/civilizations", "rule"),
                pair("religion-myth", "manual"),
            ],
            json!("Philosophy of History & Culture"),
            vec![
                pair("philosophy/history-culture", "manual"),
                pair("history", "rule"),
                pair("history/civilizations", "rule"),
            ],
            vec![
                pair("philosophy/history-culture", "rule"),
                pair("history", "rule"),
                pair("history/civilizations", "rule"),
            ],
            StatusCode::UNPROCESSABLE_ENTITY,
            StatusCode::NOT_FOUND,
        )
    );
}

/// Each entry of the list at `uri`, named by its string member `name`, with the `key` member
/// of each element of its array member `relation`.
async fn listed(
    archive: &Archive,
    uri: &str,
    name: &str,
    relation: &str,
    key: &str,
) -> Vec<(String, Vec<String>)> {
    let (_, page) = call(archive, "GET", uri, None).await;
    page["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            let related = entry[relation].as_array().unwrap().iter();
            let values = related.map(|value| match key {
                "" => value.to_string(),
                key => value[key].as_str().unwrap().to_owned(),
            });
            (entry[name].as_str().unwrap().to_owned(), values.collect())
        })
        .collect()
}

fn named(pairs: &[(&str, &[&str])]) -> Vec<(String, Vec<String>)> {
    pairs
        .iter()
        .map(|(name, values)| {
            let values = values.iter().map(|value| (*value).to_owned());
            ((*name).to_owned(), values.collect())
        })
        .collect()
}

/// A title with the subject keys of its work, the part designations of its edition, and the
/// borrowers of its item.
type Shelved<'a> = (&'a str, &'a [&'a str], &'a [&'a str], &'a [&'a str]);

#[tokio::test]
async fn each_entry_of_a_listed_page_carries_its_own_relations() {
    let archive = Archive::new("").await;
    let author = created(&archive, "/api/agents", agent("Author")).await;
    let pseudonym = created(&archive, "/api/agents", agent("Pseudonym")).await;
    created(&archive, "/api/agents", agent("Unlinked")).await;
    let links = format!("/api/agents/{}/links/{}", author["id"], pseudonym["id"]);
    call(&archive, "PUT", &links, None).await;
    let shelved: [Shelved; 3] = [
        ("Alpha", &["history"], &["v. 1", "v. 2"], &["A. Reader"]),
        ("Beta", &[], &[], &[]),
        (
            "Gamma",
            &["religion-myth"],
            &["no. 3"],
            &["C. Reader", "D. Reader"],
        ),
    ];
    for (title, keys, parts, borrowers) in shelved {
        let work = created(&archive, "/api/works", work(title, &author)).await;
        let uri = format!("/api/works/{}/subjects", work["id"]);
        send_json(&archive, "PUT", &uri, json!({ "keys": keys })).await;
        let edition = json!({"work": work["id"], "title_proper": title});
        let edition = created(&archive, "/api/editions", edition).await;
        for designation in parts {
            let uri = format!("/api/editions/{}/parts", edition["id"]);
            created(&archive, &uri, json!({ "designation": designation })).await;
        }
        let item = json!({"edition": edition["id"], "kind": "physical", "notes": title});
        let item = created(&archive, "/api/items", item).await;
        let loans = format!("/api/items/{}/loans", item["id"].as_str().unwrap());
        for (day, borrower) in borrowers.iter().enumerate() {
            let lent = json!({"borrower": borrower, "loaned_at": format!("2026-01-0{}", day + 1)});
            let loan = created(&archive, &loans, lent).await;
            let id = loan["loans"][day]["id"].clone();
            let returned = json!({"returned_at": format!("2026-01-0{}", day + 1)});
            send_json(
                &archive,
                "POST",
                &format!("/api/loans/{id}/return"),
                returned,
            )
            .await;
        }
    }
    let (author_id, pseudonym_id) = (author["id"].to_string(), pseudonym["id"].to_string());
    assert_eq!(
        (
            listed(&archive, "/api/works", "preferred_title", "subjects", "key").await,
            listed(
                &archive,
                "/api/editions",
                "title_proper",
                "parts",
                "designation"
            )
            .await,
            listed(&archive, "/api/items", "notes", "loans", "borrower").await,
            listed(&archive, "/api/agents", "authorized_name", "links", "").await,
        ),
        (
            named(&[
                ("Alpha", &["history"]),
                ("Beta", &[]),
                ("Gamma", &["religion-myth"])
            ]),
            named(&[
                ("Alpha", &["v. 1", "v. 2"]),
                ("Beta", &[]),
                ("Gamma", &["no. 3"])
            ]),
            named(&[
                ("Alpha", &["A. Reader"]),
                ("Beta", &[]),
                ("Gamma", &["C. Reader", "D. Reader"]),
            ]),
            named(&[
                ("Author", &[pseudonym_id.as_str()]),
                ("Pseudonym", &[author_id.as_str()]),
                ("Unlinked", &[]),
            ]),
        )
    );
}
