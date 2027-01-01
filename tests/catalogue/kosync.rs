use axum::body::Body;
use axum::http::StatusCode;
use folio::formats::digest::kosync_key;
use folio::store;
use serde_json::{Value, json};

use crate::support::{Archive, json, request, send};

const DOCUMENT: &str = "0b2e7c1f9a";

fn authed(method: &str, uri: &str, user: &str, password: &str) -> axum::http::request::Builder {
    request(method, uri)
        .header("x-auth-user", user)
        .header("x-auth-key", kosync_key(password))
        .header("accept", "application/vnd.koreader.v1+json")
}

async fn archive() -> Archive {
    let archive = Archive::new("").await;
    store::kosync::add_user(&archive.intake.pool, "reader", &kosync_key("secret"))
        .await
        .unwrap();
    archive
}

async fn call(archive: &Archive, request: axum::http::Request<Body>) -> (StatusCode, Value) {
    let (status, _, body) = send(archive.ui(), request).await;
    (status, json(&body))
}

#[tokio::test]
async fn registration_is_refused_and_a_wrong_account_is_unauthorized() {
    let archive = archive().await;
    let create = request("POST", "/kosync/users/create")
        .header("content-type", "application/json")
        .body(Body::from(r#"{"username":"new","password":"x"}"#))
        .unwrap();
    let cases = [
        (create, StatusCode::PAYMENT_REQUIRED, 2005),
        (
            request("GET", "/kosync/users/auth")
                .body(Body::empty())
                .unwrap(),
            StatusCode::UNAUTHORIZED,
            2001,
        ),
        (
            authed("GET", "/kosync/users/auth", "reader", "wrong")
                .body(Body::empty())
                .unwrap(),
            StatusCode::UNAUTHORIZED,
            2001,
        ),
        (
            authed("GET", "/kosync/users/auth", "nobody", "secret")
                .body(Body::empty())
                .unwrap(),
            StatusCode::UNAUTHORIZED,
            2001,
        ),
        (
            authed(
                "GET",
                &format!("/kosync/syncs/progress/{DOCUMENT}"),
                "reader",
                "x",
            )
            .body(Body::empty())
            .unwrap(),
            StatusCode::UNAUTHORIZED,
            2001,
        ),
    ];
    for (request, status, code) in cases {
        let uri = request.uri().to_string();
        let (actual, body) = call(&archive, request).await;
        assert_eq!(
            (actual, body["code"].as_i64()),
            (status, Some(code)),
            "{uri}"
        );
    }
}

#[tokio::test]
async fn progress_round_trips_per_user_and_document() {
    let archive = archive().await;
    let (auth_status, auth) = call(
        &archive,
        authed("GET", "/kosync/users/auth", "reader", "secret")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    let position = json!({
        "document": DOCUMENT,
        "progress": "/body/DocFragment[12]/body/p[3]/text().0",
        "percentage": 0.42,
        "device": "Kobo",
        "device_id": "A1B2",
    });
    let (put_status, put) = call(
        &archive,
        authed("PUT", "/kosync/syncs/progress", "reader", "secret")
            .header("content-type", "application/json")
            .body(Body::from(position.to_string()))
            .unwrap(),
    )
    .await;
    let get = |document: &str| {
        authed(
            "GET",
            &format!("/kosync/syncs/progress/{document}"),
            "reader",
            "secret",
        )
        .body(Body::empty())
        .unwrap()
    };
    let (_, stored) = call(&archive, get(DOCUMENT)).await;
    let (_, other) = call(&archive, get("ffff")).await;
    assert_eq!(
        (auth_status, auth, put_status, put["document"].clone()),
        (
            StatusCode::OK,
            json!({"authorized": "OK"}),
            StatusCode::OK,
            json!(DOCUMENT)
        )
    );
    assert_eq!(
        (
            stored["document"].clone(),
            stored["progress"].clone(),
            stored["percentage"].clone(),
            stored["device"].clone(),
            stored["device_id"].clone(),
            stored["timestamp"] == put["timestamp"],
            other,
        ),
        (
            json!(DOCUMENT),
            position["progress"].clone(),
            json!(0.42),
            json!("Kobo"),
            json!("A1B2"),
            true,
            json!({}),
        )
    );
}

#[tokio::test]
async fn invalid_progress_is_refused_with_the_reference_codes() {
    let archive = archive().await;
    let cases = [
        (
            json!({"progress": "p", "percentage": 0.1, "device": "d"}).to_string(),
            2004,
        ),
        (
            json!({"document": "a-b", "progress": "p", "percentage": 0.1, "device": "d"})
                .to_string(),
            2007,
        ),
        (
            json!({"document": DOCUMENT, "percentage": 0.1}).to_string(),
            2003,
        ),
        ("not json".to_owned(), 2003),
    ];
    for (body, code) in cases {
        let request = authed("PUT", "/kosync/syncs/progress", "reader", "secret")
            .body(Body::from(body.clone()))
            .unwrap();
        let (status, response) = call(&archive, request).await;
        assert_eq!(
            (status, response["code"].as_i64()),
            (StatusCode::FORBIDDEN, Some(code)),
            "{body}"
        );
    }
}
