use std::time::Duration;

use folio::core::model::intake::{IntakeId, IntakeStatus, StoredIntakeEntry};
use folio::intake::automate::{identify_new, watch};
use folio::intake::scan::scan;
use folio::store;
use serde_json::Value;
use tokio::sync::watch as signal;

use crate::support::{Archive, DECLINE_OPF, call, write_epub};

/// The configuration of an archive whose lookups go to Open Library only, where the abridged
/// Decline of the West scores 1 with a draft that can be filed.
const OPEN_LIBRARY_ONLY: &str = "[sources]\nuser_agent_contact = \"tests@example.org\"\n\
                                 loc.enabled = false\nlocnames.enabled = false\n\
                                 wikidata.enabled = false";

async fn with_inbox_file(archive: &Archive) {
    archive.mount_sources().await;
    write_epub(&archive.inbox().join("decline.epub"), DECLINE_OPF);
}

async fn stored(archive: &Archive, id: IntakeId) -> StoredIntakeEntry {
    store::intake::get(&archive.intake.pool, id)
        .await
        .unwrap()
        .unwrap()
}

/// The status, applied work, and automatic mark of the listed entry `id`.
fn listed(entries: &Value, id: i64) -> (Value, bool, Value) {
    let entry = entries
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["id"] == id)
        .unwrap();
    (
        entry["status"].clone(),
        entry["applied_work"].is_i64(),
        entry["applied_automatically"].clone(),
    )
}

#[tokio::test]
async fn a_new_file_that_reaches_the_threshold_is_filed_and_listed_as_applied_automatically() {
    let archive = Archive::automated(OPEN_LIBRARY_ONLY).await;
    with_inbox_file(&archive).await;
    let created = scan(&archive.intake, &[archive.inbox()]).await.unwrap();
    identify_new(&archive.intake, &created).await;
    let (_, entries) = call(&archive, "GET", "/api/intake", None).await;
    assert_eq!(
        (
            listed(&entries, created[0].0),
            archive.inbox().join("decline.epub").exists(),
            archive.files().len(),
        ),
        ((Value::from("applied"), true, Value::Bool(true)), false, 1)
    );
}

#[tokio::test]
async fn identification_files_an_entry_only_while_auto_apply_is_on() {
    let cases = [
        (
            Archive::automated(OPEN_LIBRARY_ONLY).await,
            (Value::from("applied"), true, Value::Bool(true)),
        ),
        (
            Archive::new(OPEN_LIBRARY_ONLY).await,
            (Value::from("identified"), false, Value::Bool(false)),
        ),
    ];
    for (archive, expected) in cases {
        with_inbox_file(&archive).await;
        let id = scan(&archive.intake, &[archive.inbox()]).await.unwrap()[0].0;
        let (_, identified) = call(
            &archive,
            "POST",
            &format!("/api/intake/{id}/identify"),
            None,
        )
        .await;
        let listed = (
            identified["status"].clone(),
            identified["applied_work"].is_i64(),
            identified["applied_automatically"].clone(),
        );
        assert_eq!(listed, expected);
    }
}

#[tokio::test]
async fn an_entry_that_a_person_applies_is_listed_with_its_work_and_not_as_automatic() {
    let archive = Archive::new(OPEN_LIBRARY_ONLY).await;
    with_inbox_file(&archive).await;
    let id = scan(&archive.intake, &[archive.inbox()]).await.unwrap()[0].0;
    call(
        &archive,
        "POST",
        &format!("/api/intake/{id}/identify"),
        None,
    )
    .await;
    let (_, applied) = call(&archive, "POST", &format!("/api/intake/{id}/apply"), None).await;
    let (_, entries) = call(&archive, "GET", "/api/intake", None).await;
    let entry = entries.as_array().unwrap()[0].clone();
    assert_eq!(
        (
            entry["applied_work"].clone(),
            entry["applied_automatically"].clone()
        ),
        (applied["work"].clone(), Value::Bool(false))
    );
}

#[tokio::test]
async fn the_watch_scans_and_files_the_inbox_at_once_and_stops_when_asked() {
    let archive = Archive::automated(OPEN_LIBRARY_ONLY).await;
    with_inbox_file(&archive).await;
    let (stopping, stopped) = signal::channel(false);
    let intake = std::sync::Arc::clone(&archive.intake);
    let watching = tokio::spawn(async move { watch(&intake, stopped).await });
    let mut status = None;
    for _ in 0..500 {
        let entries = store::intake::list(&archive.intake.pool, None)
            .await
            .unwrap();
        status = entries.first().map(|entry| entry.entry.status);
        if status == Some(IntakeStatus::Applied) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    stopping.send_replace(true);
    let finished = tokio::time::timeout(Duration::from_secs(5), watching).await;
    assert_eq!(
        (status, finished.is_ok()),
        (Some(IntakeStatus::Applied), true)
    );
}

#[tokio::test]
async fn the_watch_does_nothing_while_it_is_off() {
    let archive = Archive::new(OPEN_LIBRARY_ONLY).await;
    with_inbox_file(&archive).await;
    let (_stopping, stopped) = signal::channel(false);
    let finished =
        tokio::time::timeout(Duration::from_secs(5), watch(&archive.intake, stopped)).await;
    let entries = store::intake::list(&archive.intake.pool, None)
        .await
        .unwrap();
    assert_eq!((finished.is_ok(), entries.len()), (true, 0));
}

#[tokio::test]
async fn a_scan_through_the_api_identifies_its_new_files_while_the_watch_is_on() {
    let archive = Archive::automated(OPEN_LIBRARY_ONLY).await;
    with_inbox_file(&archive).await;
    let (_, scanned) = call(&archive, "POST", "/api/intake/scan", None).await;
    let id = IntakeId(scanned["entries"][0].as_i64().unwrap());
    let mut entry = stored(&archive, id).await;
    for _ in 0..500 {
        if entry.entry.status == IntakeStatus::Applied {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
        entry = stored(&archive, id).await;
    }
    assert_eq!(
        (entry.entry.status, entry.applied_automatically),
        (IntakeStatus::Applied, true)
    );
}
