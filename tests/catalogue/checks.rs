use axum::http::StatusCode;
use folio::core::model::intake::{IntakeId, IntakeStatus};
use folio::intake::IntakeError;
use folio::intake::apply::DuplicateChoice;
use folio::intake::automate::identify_new;
use folio::intake::proposal::Draft;
use folio::intake::review::{edit, identify};
use folio::intake::scan::scan;
use folio::store;
use serde_json::{Value, json};

use crate::capture::{post_capture, upload};
use crate::support::{
    Archive, DECLINE_OPF, MALWARE, Scanner, applied, call, draft, json as body_json, send,
    write_epub, write_pdf,
};

/// The configuration of an archive whose lookups go to Open Library only, where the abridged
/// Decline of the West scores 1 with a draft that can be filed.
const OPEN_LIBRARY_ONLY: &str = "[sources]\nuser_agent_contact = \"tests@example.org\"\n\
                                 loc.enabled = false\nlocnames.enabled = false\n\
                                 wikidata.enabled = false";

/// Writes a PDF whose text carries the stand-in malware signature to the inbox and records it.
async fn infected(archive: &Archive) -> IntakeId {
    write_pdf(
        &archive.inbox().join("infected.pdf"),
        &[MALWARE],
        Some("The Decline of the West"),
        None,
    );
    recorded(archive).await
}

async fn recorded(archive: &Archive) -> IntakeId {
    let created = scan(&archive.intake, &[archive.inbox()]).await.unwrap();
    assert_eq!(created.len(), 1);
    created[0]
}

/// The outcome, detail, and warning of the entry's malware check, as the API lists it.
async fn malware_check(archive: &Archive, id: IntakeId) -> (Value, Value, Value, Value) {
    let (_, entry) = call(archive, "GET", &format!("/api/intake/{}", id.0), None).await;
    let check = &entry["checks"][0];
    (
        check["outcome"].clone(),
        check["detail"].clone(),
        check["warning"].is_string().into(),
        entry["blocked"].is_string().into(),
    )
}

fn decline() -> Draft {
    serde_json::from_value(draft()).unwrap()
}

#[tokio::test]
async fn a_file_with_a_finding_is_blocked_shown_and_moved_to_the_trash_on_request() {
    let archive = Archive::new("").await;
    let id = infected(&archive).await;
    let identified = identify(&archive.intake, id).await.unwrap();
    edit(&archive.intake, id, decline()).await.unwrap();
    let manual = applied(&archive, id, DuplicateChoice::Skip).await;
    let (apply_status, _) = call(
        &archive,
        "POST",
        &format!("/api/intake/{}/apply", id.0),
        None,
    )
    .await;
    let shown = malware_check(&archive, id).await;
    let (trash_status, trashed) = call(
        &archive,
        "POST",
        &format!("/api/intake/{}/trash", id.0),
        None,
    )
    .await;
    assert_eq!(
        (
            identified.entry.status,
            identified.entry.proposal.is_none(),
            matches!(manual, Err(IntakeError::Blocked { .. })),
            apply_status,
            shown,
            archive.files().len(),
            trash_status,
            trashed["status"].clone(),
            archive.trash.names(),
            archive.inbox().join("infected.pdf").exists(),
        ),
        (
            IntakeStatus::Review,
            true,
            true,
            StatusCode::CONFLICT,
            (
                json!("found"),
                json!("Eicar-Test-Signature"),
                json!(false),
                json!(true)
            ),
            0,
            StatusCode::OK,
            json!("rejected"),
            vec!["infected.pdf".to_owned()],
            false,
        )
    );
}

#[tokio::test]
async fn a_clean_entry_cannot_be_moved_to_the_trash() {
    let archive = Archive::new("").await;
    write_epub(&archive.inbox().join("decline.epub"), DECLINE_OPF);
    let id = recorded(&archive).await;
    identify(&archive.intake, id).await.unwrap();
    let (status, _) = call(
        &archive,
        "POST",
        &format!("/api/intake/{}/trash", id.0),
        None,
    )
    .await;
    assert_eq!(
        (status, archive.trash.names().len()),
        (StatusCode::CONFLICT, 0)
    );
}

#[tokio::test]
async fn automatic_intake_never_files_a_file_with_a_finding() {
    let archive = Archive::automated(OPEN_LIBRARY_ONLY).await;
    archive.mount_sources().await;
    let id = infected(&archive).await;
    identify_new(&archive.intake, &[id]).await;
    let stored = store::intake::get(&archive.intake.pool, id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (stored.entry.status, archive.files().len()),
        (IntakeStatus::Review, 0)
    );
}

#[tokio::test]
async fn a_file_is_scanned_once_per_content() {
    let archive = Archive::new("").await;
    write_epub(&archive.inbox().join("decline.epub"), DECLINE_OPF);
    let id = recorded(&archive).await;
    identify(&archive.intake, id).await.unwrap();
    identify(&archive.intake, id).await.unwrap();
    edit(&archive.intake, id, decline()).await.unwrap();
    applied(&archive, id, DuplicateChoice::Skip).await.unwrap();
    assert_eq!(archive.clamav.scans(), 1);
}

#[tokio::test]
async fn a_missing_scanner_blocks_applying_until_a_scan_succeeds() {
    let archive = Archive::automated(OPEN_LIBRARY_ONLY).await;
    archive.mount_sources().await;
    archive.clamav.set(Scanner::Missing);
    write_epub(&archive.inbox().join("decline.epub"), DECLINE_OPF);
    let id = recorded(&archive).await;
    identify_new(&archive.intake, &[id]).await;
    let waiting = store::intake::get(&archive.intake.pool, id)
        .await
        .unwrap()
        .unwrap();
    let shown = malware_check(&archive, id).await;
    let refused = applied(&archive, id, DuplicateChoice::Skip).await;
    archive.clamav.set(Scanner::Working);
    let filed = applied(&archive, id, DuplicateChoice::Skip).await;
    assert_eq!(
        (
            waiting.entry.status,
            shown.0,
            shown.3,
            matches!(refused, Err(IntakeError::Blocked { .. })),
            filed.is_ok(),
        ),
        (
            IntakeStatus::Review,
            json!("error"),
            json!(true),
            true,
            true
        )
    );
}

#[tokio::test]
async fn old_signatures_warn_on_the_entry_without_blocking_it() {
    let archive = Archive::new("").await;
    archive.clamav.set(Scanner::Old);
    write_epub(&archive.inbox().join("decline.epub"), DECLINE_OPF);
    let id = recorded(&archive).await;
    identify(&archive.intake, id).await.unwrap();
    let shown = malware_check(&archive, id).await;
    edit(&archive.intake, id, decline()).await.unwrap();
    let filed = applied(&archive, id, DuplicateChoice::Skip).await;
    assert_eq!(
        (shown, filed.is_ok()),
        (
            (json!("clean"), Value::Null, json!(true), json!(false)),
            true
        )
    );
}

#[tokio::test]
async fn a_disabled_check_is_skipped_and_scans_nothing() {
    let archive = Archive::new("[checks.malware]\nenabled = false").await;
    let id = infected(&archive).await;
    identify(&archive.intake, id).await.unwrap();
    let shown = malware_check(&archive, id).await;
    edit(&archive.intake, id, decline()).await.unwrap();
    let filed = applied(&archive, id, DuplicateChoice::Skip).await;
    assert_eq!(
        (shown.0, shown.3, filed.is_ok(), archive.clamav.scans()),
        (json!("skipped"), json!(false), true, 0)
    );
}

#[tokio::test]
async fn a_capture_photo_with_a_finding_blocks_its_entry() {
    let archive = Archive::new(OPEN_LIBRARY_ONLY).await;
    archive.mount_sources().await;
    let capture = json!({"uuid": "0b4f6a2e-1c3d-4e5f-8a9b-0c1d2e3f4a5b", "isbn": "0-19-506634-0"});
    let photo = [b"\xff\xd8\xff".as_slice(), MALWARE.as_bytes()].concat();
    let body = upload(&capture, &[("image/jpeg", &photo)]);
    let (_, _, acknowledged) = send(archive.capture(), post_capture(body)).await;
    let id = IntakeId(body_json(&acknowledged)["entry"].as_i64().unwrap());
    identify(&archive.intake, id).await.unwrap();
    let (_, entry) = call(&archive, "GET", &format!("/api/intake/{}", id.0), None).await;
    let (apply_status, _) = call(
        &archive,
        "POST",
        &format!("/api/intake/{}/apply", id.0),
        None,
    )
    .await;
    assert_eq!(
        (
            entry["checks"][0]["outcome"].clone(),
            entry["checks"][0]["file"]
                .as_str()
                .is_some_and(|file| file.ends_with("/0.jpg")),
            apply_status,
        ),
        (json!("found"), true, StatusCode::CONFLICT)
    );
}
