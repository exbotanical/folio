use axum::http::StatusCode;
use folio::core::model::intake::{IntakeId, IntakeStatus};
use folio::formats::digest::sha256;
use folio::intake::IntakeError;
use folio::intake::apply::{ApplyOutcome, DuplicateChoice, apply, apply_automatically};
use folio::intake::automate::identify_new;
use folio::intake::proposal::{Draft, Proposal};
use folio::intake::review::{edit, identify};
use folio::intake::scan::scan;
use folio::store;
use serde_json::{Value, json};

use crate::support::{Archive, DECLINE_OPF, ISBN, call, draft, filed, write_epub};

/// Another EPUB of the abridged Decline of the West, whose bytes differ from the filed one's.
const OTHER_PRINTING: &str = r#"    <dc:identifier id="uid">urn:isbn:9780195066340</dc:identifier>
    <dc:title>The Decline of the West</dc:title>
    <dc:creator>Oswald Spengler</dc:creator>
    <dc:publisher>Oxford University Press</dc:publisher>
    <dc:date>1991</dc:date>"#;

/// The configuration of an archive whose lookups go to Open Library only, where the abridged
/// Decline of the West scores 1 with a draft that can be filed.
const OPEN_LIBRARY_ONLY: &str = "[sources]\nuser_agent_contact = \"tests@example.org\"\n\
                                 loc.enabled = false\nlocnames.enabled = false\n\
                                 wikidata.enabled = false";

/// Records the inbox and returns its one new entry.
async fn recorded(archive: &Archive) -> IntakeId {
    let created = scan(&archive.intake, &[archive.inbox()]).await.unwrap();
    assert_eq!(created.len(), 1);
    created[0]
}

fn proposal_of(value: Option<Value>) -> Proposal {
    serde_json::from_value(value.unwrap()).unwrap()
}

#[tokio::test]
async fn a_file_identical_to_an_archived_file_is_marked_its_duplicate_and_never_filed() {
    for copy_of_archive in [false, true] {
        let archive = Archive::new("").await;
        let applied = filed(&archive).await;
        let inbox_file = archive.inbox().join("again.epub");
        if copy_of_archive {
            let archived = archive.root().join(applied["file"].as_str().unwrap());
            std::fs::copy(archived, &inbox_file).unwrap();
        } else {
            write_epub(&inbox_file, DECLINE_OPF);
        }
        let id = recorded(&archive).await;
        let identified = identify(&archive.intake, id).await.unwrap();
        let duplicate = proposal_of(identified.entry.proposal).duplicate.unwrap();
        let (apply_status, _) = call(
            &archive,
            "POST",
            &format!("/api/intake/{}/apply", id.0),
            None,
        )
        .await;
        assert_eq!(
            (
                identified.entry.status,
                duplicate.item.0,
                duplicate.identical,
                apply_status,
                inbox_file.exists(),
                archive.files().len(),
            ),
            (
                IntakeStatus::Rejected,
                applied["item"].as_str().unwrap().to_owned(),
                true,
                StatusCode::CONFLICT,
                true,
                1,
            ),
            "copy of the archive file: {copy_of_archive}"
        );
    }
}

/// Files the abridged Decline of the West as an EPUB, then records and drafts another EPUB of
/// its edition; returns the filed apply and the new entry, whose proposal names the filed item.
async fn same_edition(archive: &Archive) -> (Value, IntakeId) {
    let applied = filed(archive).await;
    write_epub(&archive.inbox().join("other.epub"), OTHER_PRINTING);
    let id = recorded(archive).await;
    let draft: Draft = serde_json::from_value(draft()).unwrap();
    let edited = edit(&archive.intake, id, draft).await.unwrap();
    let duplicate = proposal_of(edited.entry.proposal).duplicate.unwrap();
    assert_eq!(
        (duplicate.item.0.as_str(), duplicate.identical),
        (applied["item"].as_str().unwrap(), false)
    );
    (applied, id)
}

#[tokio::test]
async fn a_file_of_an_archived_edition_and_format_is_skipped_replaced_or_kept_as_chosen() {
    for choice in [
        DuplicateChoice::Skip,
        DuplicateChoice::Replace,
        DuplicateChoice::KeepBoth,
    ] {
        let archive = Archive::new("").await;
        let (filed, id) = same_edition(&archive).await;
        let old_file = filed["file"].as_str().unwrap().to_owned();
        let old_item = filed["item"].as_str().unwrap().to_owned();
        let source = sha256(&archive.inbox().join("other.epub")).unwrap();
        let outcome = apply(&archive.intake, id, choice).await.unwrap();
        let entry = store::intake::get(&archive.intake.pool, id)
            .await
            .unwrap()
            .unwrap();
        // The item whose file was made from the new inbox file: the archived item after a
        // replace, a new item after keep both, and none after a skip.
        let made_from_source = store::items::with_digest(&archive.intake.pool, &source)
            .await
            .unwrap()
            .map(|(item, _)| item.0);
        let summary = match outcome {
            ApplyOutcome::Skipped(skipped) => ("skipped", skipped.duplicate_of.0 == old_item, None),
            ApplyOutcome::Applied(applied) => {
                ("applied", applied.item.0 == old_item, applied.replaced)
            }
        };
        let (expected, archived, trashed) = match choice {
            DuplicateChoice::Skip => (("skipped", true, None), 1, 0),
            DuplicateChoice::Replace => (("applied", true, Some(old_file.clone())), 1, 1),
            DuplicateChoice::KeepBoth => (("applied", false, None), 2, 0),
        };
        let replaced = made_from_source.as_deref() == Some(old_item.as_str());
        assert_eq!(
            (
                summary,
                archive.files().len(),
                archive.trash.names().len(),
                archive.inbox().join("other.epub").exists(),
                entry.entry.status,
                replaced,
            ),
            (
                expected,
                archived,
                trashed,
                choice == DuplicateChoice::Skip,
                if choice == DuplicateChoice::Skip {
                    IntakeStatus::Rejected
                } else {
                    IntakeStatus::Applied
                },
                choice == DuplicateChoice::Replace,
            ),
            "{choice:?}"
        );
    }
}

#[tokio::test]
async fn the_api_applies_a_duplicate_with_the_choice_in_its_body() {
    let archive = Archive::new("").await;
    let (_, id) = same_edition(&archive).await;
    let (status, outcome) = call(
        &archive,
        "POST",
        &format!("/api/intake/{}/apply", id.0),
        Some(json!({"duplicate": "keep_both"})),
    )
    .await;
    assert_eq!(
        (status, outcome["outcome"].clone(), archive.files().len()),
        (StatusCode::OK, json!("applied"), 2)
    );
}

#[tokio::test]
async fn automatic_intake_leaves_a_duplicate_in_review() {
    let archive = Archive::automated(OPEN_LIBRARY_ONLY).await;
    archive.mount_sources().await;
    write_epub(&archive.inbox().join("decline.epub"), DECLINE_OPF);
    let first = scan(&archive.intake, &[archive.inbox()]).await.unwrap();
    identify_new(&archive.intake, &first).await;
    write_epub(&archive.inbox().join("other.epub"), OTHER_PRINTING);
    let second = recorded(&archive).await;
    identify_new(&archive.intake, &[second]).await;
    let waiting = store::intake::get(&archive.intake.pool, second)
        .await
        .unwrap()
        .unwrap();
    let automatic = apply_automatically(&archive.intake, second).await;
    let held = store::intake::get(&archive.intake.pool, second)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (
            waiting.entry.status,
            proposal_of(waiting.entry.proposal).duplicate.is_some(),
            matches!(automatic, Err(IntakeError::Duplicate { .. })),
            held.entry.status,
            archive.files().len(),
        ),
        (IntakeStatus::Review, true, true, IntakeStatus::Review, 1)
    );
}

#[tokio::test]
async fn a_further_physical_copy_is_no_duplicate_and_the_review_counts_the_copies() {
    let archive = Archive::new(OPEN_LIBRARY_ONLY).await;
    archive.mount_sources().await;
    let mut copies = Vec::new();
    for _ in 0..2 {
        let (_, entry) = call(
            &archive,
            "POST",
            "/api/intake/physical",
            Some(json!({"isbn": ISBN})),
        )
        .await;
        let proposal = entry["proposal"].clone();
        copies.push((proposal["copies"].clone(), proposal["duplicate"].clone()));
        let (status, outcome) = call(
            &archive,
            "POST",
            &format!("/api/intake/{}/apply", entry["id"]),
            None,
        )
        .await;
        assert_eq!(
            (status, outcome["outcome"].clone()),
            (StatusCode::OK, json!("applied"))
        );
    }
    assert_eq!(copies, [(json!(0), Value::Null), (json!(1), Value::Null)]);
}
