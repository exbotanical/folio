use std::path::Path;
use std::time::{Duration, SystemTime};

use folio::core::model::edition::{
    Classification, ClassificationScheme, Identifier, IdentifierScheme, Part,
};
use folio::core::model::intake::{IntakeId, IntakeOrigin, IntakeStatus};
use folio::core::model::item::ItemKind;
use folio::core::model::role::Role;
use folio::core::model::work::WorkType;
use folio::formats::digest::sha256;
use folio::formats::epub::Epub;
use folio::formats::{Format, WriteBlock};
use folio::intake::IntakeError;
use folio::intake::apply::DuplicateChoice;
use folio::intake::proposal::{ContributorDraft, Draft, EditionDraft, ItemDraft, WorkDraft};
use folio::intake::review::{edit, identify};
use folio::intake::scan::{scan, scan_inbox};
use folio::store;
use serde_json::json;

use crate::support::{
    Archive, DECLINE_OPF, ISBN, applied, encrypt_pdf, sign_pdf, write_epub, write_pdf,
};

const SPENGLER: &str = "Spengler, Oswald, 1880-1936";
const SPENGLER_URI: &str = "http://id.loc.gov/authorities/names/n50021162";

fn person(name: &str, role: Role) -> ContributorDraft {
    ContributorDraft {
        name: name.into(),
        role: Some(role),
        authorized_name: None,
        lc_uri: None,
        wikidata_id: None,
    }
}

/// The draft of the abridged Decline of the West with the ISBN `isbn`.
fn decline(isbn: &str, kind: ItemKind) -> Draft {
    Draft {
        work: WorkDraft {
            preferred_title: "The Decline of the West".into(),
            original_title: Some("Untergang des Abendlandes".into()),
            titles: vec![],
            original_language: Some("ger".into()),
            first_published: None,
            work_type: WorkType::Monograph,
            form: None,
            subjects: vec![],
            contributors: vec![ContributorDraft {
                authorized_name: Some(SPENGLER.into()),
                lc_uri: Some(SPENGLER_URI.into()),
                ..person("Spengler, Oswald", Role::Author)
            }],
            fields: serde_json::Map::new(),
        },
        edition: EditionDraft {
            title_proper: "The decline of the West".into(),
            subtitle: None,
            non_filing: Some(4),
            language: Some("eng".into()),
            translated_from: Some("ger".into()),
            publisher: Some("Oxford University Press".into()),
            place: Some("New York".into()),
            year: Some(1991),
            edition_statement: None,
            pages: Some(414),
            is_translation: None,
            series: None,
            identifiers: vec![Identifier {
                scheme: IdentifierScheme::Isbn13,
                value: isbn.into(),
            }],
            classifications: vec![
                Classification {
                    scheme: ClassificationScheme::Lcc,
                    value: "CB83 .S63 1991".into(),
                    source: Some("loc".into()),
                },
                Classification {
                    scheme: ClassificationScheme::Lcsh,
                    value: "Civilization--History".into(),
                    source: Some("loc".into()),
                },
            ],
            contributors: vec![person("Charles Francis Atkinson", Role::Translator)],
            part: None,
            cover_url: None,
            fields: serde_json::Map::new(),
        },
        item: ItemDraft::new(kind),
    }
}

/// Records the inbox and returns the one new entry.
async fn scanned(archive: &Archive) -> IntakeId {
    let created = scan(&archive.intake, &[archive.inbox()]).await.unwrap();
    assert_eq!(created.len(), 1);
    created[0]
}

/// Writes a book file named `name`, whose content differs by name, as the only file in the
/// inbox, records it, gives it `draft`, and applies it, keeping an archived file of the same
/// edition and format beside it.
async fn file(archive: &Archive, name: &str, draft: Draft) -> folio::intake::apply::Applied {
    let path = archive.inbox().join(name);
    match Path::new(name).extension().and_then(|e| e.to_str()) {
        Some("epub") => write_epub(&path, DECLINE_OPF),
        _ => write_pdf(&path, &[name], Some("The Decline of the West"), None),
    }
    let id = scanned(archive).await;
    edit(&archive.intake, id, draft).await.unwrap();
    applied(archive, id, DuplicateChoice::KeepBoth)
        .await
        .unwrap()
}

async fn work_ids(archive: &Archive) -> Vec<i64> {
    store::works::ids(&archive.intake.pool)
        .await
        .unwrap()
        .into_iter()
        .map(|id| id.0)
        .collect()
}

#[tokio::test]
async fn a_new_work_is_identified_filed_with_its_metadata_and_sorted() {
    let archive = Archive::new("[sources]\nuser_agent_contact = \"tests@example.org\"").await;
    archive.mount_sources().await;
    let source = archive.inbox().join("decline.epub");
    write_epub(&source, DECLINE_OPF);
    let id = scanned(&archive).await;

    let identified = identify(&archive.intake, id).await.unwrap();
    let proposal: folio::intake::proposal::Proposal =
        serde_json::from_value(identified.entry.proposal.clone().unwrap()).unwrap();
    assert_eq!(identified.entry.status, IntakeStatus::Review);
    assert!(proposal.top_score() >= 0.7, "{}", proposal.top_score());
    let mut draft = proposal.draft.clone();
    assert_eq!(
        (
            draft.work.preferred_title.as_str(),
            draft.work.contributors[0].authorized_name.as_deref(),
            draft.edition.title_proper.as_str(),
        ),
        (
            "The Decline of the West",
            Some(SPENGLER),
            "The Decline of the West"
        )
    );
    draft
        .edition
        .contributors
        .retain(|contributor| contributor.role.is_some());
    edit(&archive.intake, id, draft).await.unwrap();

    let applied = applied(&archive, id, DuplicateChoice::Skip).await.unwrap();
    let name = applied.file.clone().unwrap();
    let target = archive.root().join(&name);
    let written = Epub.read(&target).unwrap();
    let mut conn = store::acquire(&archive.intake.pool).await.unwrap();
    let work = store::works::get(&mut conn, applied.work)
        .await
        .unwrap()
        .unwrap();
    let author = store::agents::get(&mut conn, work.contributions[0].agent)
        .await
        .unwrap()
        .unwrap();
    let subjects: Vec<String> = store::subjects::of_work(&archive.intake.pool, applied.work)
        .await
        .unwrap()
        .into_iter()
        .map(|subject| subject.key)
        .collect();
    let stored = store::intake::get(&archive.intake.pool, id)
        .await
        .unwrap()
        .unwrap();
    assert!(
        name.starts_with("Spengler, Oswald - The Decline of the West (1991) [")
            && name.ends_with("].epub"),
        "{name}"
    );
    assert_eq!(
        (
            source.exists(),
            applied.source_removed,
            written.title.as_deref(),
            written.creators[0].file_as.as_deref(),
            work.preferred_title.as_str(),
            author.lc_uri.as_deref(),
            author.sort_name.as_str(),
            subjects,
            work.form.map(|form| form.key),
            stored.entry.status,
        ),
        (
            false,
            true,
            Some("The Decline of the West"),
            Some("Spengler, Oswald"),
            "The Decline of the West",
            Some(SPENGLER_URI),
            "Spengler, Oswald",
            vec!["philosophy/history-culture".to_owned()],
            Some("nonfiction".to_owned()),
            IntakeStatus::Applied,
        )
    );
}

#[tokio::test]
async fn a_second_format_of_an_edition_is_another_item_of_it() {
    let archive = Archive::new("").await;
    let epub = file(&archive, "decline.epub", decline(ISBN, ItemKind::File)).await;
    let pdf = file(&archive, "decline.pdf", decline(ISBN, ItemKind::File)).await;
    assert_eq!(
        (
            pdf.work,
            pdf.edition,
            archive.files().len(),
            work_ids(&archive).await.len()
        ),
        (epub.work, epub.edition, 2, 1)
    );
    assert_ne!(pdf.item, epub.item);
}

#[tokio::test]
async fn another_edition_matches_its_work_by_preferred_title_and_first_author() {
    let archive = Archive::new("").await;
    let first = file(&archive, "a.epub", decline(ISBN, ItemKind::File)).await;
    let mut other = decline("9780394425238", ItemKind::File);
    other.work.contributors[0].lc_uri = None;
    other.edition.title_proper = "The decline of the West, abridged".into();
    let second = file(&archive, "b.pdf", other).await;
    let mut unrelated = decline("9780140447552", ItemKind::File);
    unrelated.work.contributors = vec![person("Ernst Jünger", Role::Author)];
    let third = file(&archive, "c.pdf", unrelated).await;
    assert_eq!(second.work, first.work);
    assert_ne!(second.edition, first.edition);
    assert_ne!(third.work, first.work);
}

#[tokio::test]
async fn volumes_of_a_set_are_parts_of_one_edition() {
    let archive = Archive::new("[naming]\nitem_id = false").await;
    let mut names = Vec::new();
    let mut editions = Vec::new();
    for (index, designation) in ["v. 1", "v. 2"].into_iter().enumerate() {
        let mut draft = decline(ISBN, ItemKind::File);
        draft.edition.part = Some(Part {
            designation: designation.into(),
            title: None,
        });
        let applied = file(&archive, &format!("{index}.pdf"), draft).await;
        names.push(applied.file.unwrap());
        editions.push(applied.edition);
    }
    let parts = store::editions::parts(&archive.intake.pool, editions[0])
        .await
        .unwrap();
    assert_eq!(
        (
            names,
            editions[0] == editions[1],
            parts
                .into_iter()
                .map(|(_, part)| part.designation)
                .collect::<Vec<_>>(),
        ),
        (
            vec![
                "Spengler, Oswald - The Decline of the West (1991) - v. 01.pdf".to_owned(),
                "Spengler, Oswald - The Decline of the West (1991) - v. 02.pdf".to_owned(),
            ],
            true,
            vec!["v. 1".to_owned(), "v. 2".to_owned()],
        )
    );
}

#[tokio::test]
async fn a_signed_or_encrypted_pdf_is_filed_with_its_bytes_unchanged_and_the_reason_recorded() {
    type Block = fn(&Path);
    let cases: [(Block, &str, WriteBlock); 2] = [
        (sign_pdf, "signed", WriteBlock::Signed),
        (encrypt_pdf, "encrypted", WriteBlock::Encrypted),
    ];
    for (block, reason, expected) in cases {
        let archive = Archive::new("").await;
        let source = archive.inbox().join("blocked.pdf");
        write_pdf(
            &source,
            &["text"],
            Some("Blocked Book"),
            Some("Oswald Spengler"),
        );
        block(&source);
        let digest = sha256(&source).unwrap();
        let id = scanned(&archive).await;

        let identified = identify(&archive.intake, id).await.unwrap();
        let proposal = identified.entry.proposal.unwrap();
        let applied = applied(&archive, id, DuplicateChoice::Skip).await.unwrap();
        let target = archive.root().join(applied.file.unwrap());
        assert_eq!(
            (
                proposal["write_block"].as_str(),
                proposal["draft"]["edition"]["title_proper"].as_str(),
                applied.write_block,
                sha256(&target).unwrap(),
                source.exists(),
            ),
            (
                Some(reason),
                Some("Blocked Book"),
                Some(expected),
                digest,
                false
            ),
            "{reason}"
        );
    }
}

#[tokio::test]
async fn a_failure_mid_apply_leaves_the_source_and_the_catalogue_unchanged() {
    let archive = Archive::new("[naming]\nitem_id = false").await;
    let source = archive.inbox().join("decline.epub");
    write_epub(&source, DECLINE_OPF);
    let id = scanned(&archive).await;
    let taken = archive
        .root()
        .join("Spengler, Oswald - The Decline of the West (1991).epub");
    std::fs::write(&taken, "another book").unwrap();
    let mut invalid_fields = decline(ISBN, ItemKind::File);
    invalid_fields.item.fields = json!({"condition": "mint"}).as_object().unwrap().clone();
    let cases = [
        (decline(ISBN, ItemKind::File), "exists"),
        (invalid_fields, "store"),
        (decline(ISBN, ItemKind::Physical), "invalid"),
    ];
    for (draft, expected) in cases {
        edit(&archive.intake, id, draft).await.unwrap();
        let kind = match applied(&archive, id, DuplicateChoice::Skip).await {
            Err(IntakeError::Exists { .. }) => "exists",
            Err(IntakeError::Store(_)) => "store",
            Err(IntakeError::InvalidDraft { .. }) => "invalid",
            other => panic!("{other:?}"),
        };
        let stored = store::intake::get(&archive.intake.pool, id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (
                kind,
                source.exists(),
                work_ids(&archive).await,
                std::fs::read_to_string(&taken).unwrap(),
                archive.files().len(),
                stored.entry.status,
            ),
            (
                expected,
                true,
                vec![],
                "another book".to_owned(),
                1,
                IntakeStatus::Review
            )
        );
    }
}

#[tokio::test]
async fn a_scan_skips_recorded_hidden_and_unsupported_files() {
    let archive = Archive::new("").await;
    let inbox = archive.inbox();
    write_epub(&inbox.join("a.epub"), DECLINE_OPF);
    std::fs::copy(inbox.join("a.epub"), inbox.join("copy.epub")).unwrap();
    write_epub(&inbox.join(".hidden.epub"), DECLINE_OPF);
    std::fs::write(inbox.join("notes.txt"), "text").unwrap();
    std::fs::create_dir(inbox.join("nested")).unwrap();
    write_pdf(&inbox.join("nested/b.pdf"), &["b"], None, None);
    let first = scan(&archive.intake, std::slice::from_ref(&inbox))
        .await
        .unwrap();
    let second = scan(&archive.intake, &[inbox]).await.unwrap();
    assert_eq!((first.len(), second.len()), (2, 0));
}

#[tokio::test]
async fn an_inbox_scan_records_only_the_files_that_have_settled() {
    let archive = Archive::settling("").await;
    let inbox = archive.inbox();
    let hour_ago = SystemTime::now() - Duration::from_secs(3600);
    for (name, modified) in [
        ("settled.epub", Some(hour_ago)),
        (".hidden.epub", Some(hour_ago)),
        ("written.epub", None),
    ] {
        let path = inbox.join(name);
        write_epub(&path, DECLINE_OPF);
        if let Some(modified) = modified {
            let file = std::fs::File::options().write(true).open(&path).unwrap();
            file.set_modified(modified).unwrap();
        }
    }
    let created = scan_inbox(&archive.intake).await.unwrap();
    let mut paths = Vec::new();
    for id in created {
        let stored = store::intake::get(&archive.intake.pool, id)
            .await
            .unwrap()
            .unwrap();
        if let IntakeOrigin::Inbox { path, .. } = stored.entry.origin {
            paths.push(path);
        }
    }
    assert_eq!(paths, [inbox.join("settled.epub").display().to_string()]);
}
