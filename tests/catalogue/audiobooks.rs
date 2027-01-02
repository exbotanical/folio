use std::path::{Path, PathBuf};

use axum::body::Body;
use axum::http::{StatusCode, header};
use folio::core::model::intake::{IntakeId, IntakeOrigin, IntakeStatus};
use folio::core::model::item::{AudioSummary, ItemId};
use folio::core::model::role::Role;
use folio::formats::audiobook::Audiobook;
use folio::formats::{Creator, Format, digest, folder};
use folio::intake::IntakeError;
use folio::intake::apply::{Applied, ApplyOutcome, DuplicateChoice, apply};
use folio::intake::check::CheckOutcome;
use folio::intake::proposal::{Draft, Proposal};
use folio::intake::review::{edit, identify};
use folio::intake::scan::{scan, scan_inbox};
use folio::store;
use serde_json::json;

use crate::support::{Archive, MALWARE, applied, call, request, send};

const ISBN: &str = "9780140275360";
const NAME: &str = "Homer - The Iliad (1992)";

/// The audiobook and ignore patterns of an inbox whose audiobooks are the folders in
/// `inbox/audiobooks`, except its folder of partial downloads.
const AUDIOBOOKS: &str = "audiobooks = [\"{root}/inbox/audiobooks/*\"]\n\
                          ignore = [\"{root}/inbox/audiobooks/incomplete\"]";

/// The audiobook pattern of an archive whose audiobooks are the folders in its inbox.
const INBOX_AUDIOBOOKS: &str = "audiobooks = [\"{root}/inbox/*\"]";

/// The configuration of an archive whose audiobooks are the folders in its inbox and whose file
/// names carry no item ID.
const UNNUMBERED: &str = "audiobooks = [\"{root}/inbox/*\"]\n[naming]\nitem_id = false";

/// Copies the one-second fixture `track.<extension>` to `path`.
fn track(path: &Path, extension: &str) {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("testdata/audio")
        .join(format!("track.{extension}"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::copy(source, path).unwrap();
}

/// Appends a byte to the file, so that its SHA-256 differs from that of the fixture it copies.
fn distinguish(path: &Path) {
    let mut file = std::fs::File::options().append(true).open(path).unwrap();
    std::io::Write::write_all(&mut file, b"\0").unwrap();
}

/// An audiobook folder of two discs and a cover image.
fn iliad_folder(path: &Path) {
    track(&path.join("CD1/01.mp3"), "mp3");
    track(&path.join("CD2/01.m4a"), "m4a");
    std::fs::write(path.join("cover.jpg"), "jpeg").unwrap();
}

/// The draft of Fagles's Iliad read by Derek Jacobi, with the ISBN `isbn`.
fn iliad(isbn: &str) -> Draft {
    serde_json::from_value(json!({
        "work": {
            "preferred_title": "The Iliad",
            "work_type": "audio",
            "contributors": [{"name": "Homer", "role": "aut"}],
        },
        "edition": {
            "title_proper": "The Iliad",
            "language": "eng",
            "year": 1992,
            "identifiers": [{"scheme": "isbn13", "value": isbn}],
            "contributors": [{"name": "Derek Jacobi", "role": "nrt"}],
        },
        "item": {"kind": "file"},
    }))
    .unwrap()
}

/// Records `paths` as inbox entries and returns the one new entry.
async fn recorded(archive: &Archive, paths: &[PathBuf]) -> IntakeId {
    let created = scan(&archive.intake, paths).await.unwrap();
    assert_eq!(created.len(), 1);
    created[0]
}

/// Records the folder `path`, gives it the Iliad draft, and applies it with `choice`.
async fn file_folder(
    archive: &Archive,
    path: &Path,
    choice: DuplicateChoice,
) -> Result<ApplyOutcome, IntakeError> {
    let id = recorded(archive, &[path.to_owned()]).await;
    edit(&archive.intake, id, iliad(ISBN)).await.unwrap();
    apply(&archive.intake, id, choice).await
}

/// Files the Iliad folder from the inbox.
async fn filed(archive: &Archive) -> Applied {
    let source = archive.inbox().join("The Iliad");
    iliad_folder(&source);
    match file_folder(archive, &source, DuplicateChoice::Skip)
        .await
        .unwrap()
    {
        ApplyOutcome::Applied(applied) => applied,
        ApplyOutcome::Skipped(skipped) => panic!("skipped: {skipped:?}"),
    }
}

async fn work_count(archive: &Archive) -> usize {
    store::works::ids(&archive.intake.pool).await.unwrap().len()
}

fn proposal_of(value: Option<serde_json::Value>) -> Proposal {
    serde_json::from_value(value.unwrap()).unwrap()
}

#[tokio::test]
async fn an_inbox_scan_records_audiobook_folders_and_m4b_files_and_never_music() {
    let cases: [(&str, &str, &[&str]); 4] = [
        ("inbox", "", &["inbox/book.m4b"]),
        (
            "inbox",
            AUDIOBOOKS,
            &[
                "inbox/audiobooks/Iliad",
                "inbox/audiobooks/The Hobbit",
                "inbox/book.m4b",
            ],
        ),
        (
            "inbox/**",
            "",
            &[
                "inbox/audiobooks/The Hobbit/extras/bonus.m4b",
                "inbox/book.m4b",
            ],
        ),
        (
            "inbox/**",
            AUDIOBOOKS,
            &[
                "inbox/audiobooks/Iliad",
                "inbox/audiobooks/The Hobbit",
                "inbox/book.m4b",
            ],
        ),
    ];
    for (inbox, extra, expected) in cases {
        let archive = Archive::with_inbox(inbox, extra).await;
        let base = archive.inbox();
        track(&base.join("book.m4b"), "m4b");
        track(&base.join("song.mp3"), "mp3");
        track(&base.join("audiobooks/The Hobbit/CD1/01.mp3"), "mp3");
        track(&base.join("audiobooks/The Hobbit/CD2/01.mp3"), "mp3");
        track(&base.join("audiobooks/The Hobbit/extras/bonus.m4b"), "m4b");
        distinguish(&base.join("audiobooks/The Hobbit/extras/bonus.m4b"));
        track(&base.join("audiobooks/Iliad/01.opus"), "opus");
        track(&base.join("audiobooks/Iliad/02.opus"), "opus");
        track(&base.join("audiobooks/incomplete/Book/01.mp3"), "mp3");
        track(&base.join("audiobooks/empty/notes.txt"), "mp3");
        track(&base.join("music/Album/01.flac"), "flac");
        track(&base.join("music/Album/02.flac"), "flac");
        let mut paths = Vec::new();
        for id in scan_inbox(&archive.intake).await.unwrap() {
            let stored = store::intake::get(&archive.intake.pool, id)
                .await
                .unwrap()
                .unwrap();
            if let IntakeOrigin::Inbox { path, .. } = stored.entry.origin {
                let path = PathBuf::from(path);
                let relative = path.strip_prefix(archive.dir.path()).unwrap();
                paths.push(relative.display().to_string());
            }
        }
        assert_eq!(paths, expected, "{inbox} {extra}");
    }
}

#[tokio::test]
async fn an_import_records_a_folder_as_an_audiobook_only_when_a_pattern_names_it() {
    let cases: [(&str, &[&str]); 2] = [
        ("", &["inbox/The Iliad/CD2/02.m4b", "inbox/book.m4b"]),
        (
            INBOX_AUDIOBOOKS,
            &["inbox/Album", "inbox/The Iliad", "inbox/book.m4b"],
        ),
    ];
    for (extra, expected) in cases {
        let archive = Archive::new(extra).await;
        let base = archive.inbox();
        iliad_folder(&base.join("The Iliad"));
        track(&base.join("The Iliad/CD2/02.m4b"), "m4b");
        track(&base.join("Album/01.flac"), "flac");
        track(&base.join("book.m4b"), "m4b");
        distinguish(&base.join("book.m4b"));
        let mut paths = Vec::new();
        for id in scan(&archive.intake, std::slice::from_ref(&base))
            .await
            .unwrap()
        {
            let stored = store::intake::get(&archive.intake.pool, id)
                .await
                .unwrap()
                .unwrap();
            if let IntakeOrigin::Inbox { path, .. } = stored.entry.origin {
                let path = PathBuf::from(path);
                let relative = path.strip_prefix(archive.dir.path()).unwrap();
                paths.push(relative.display().to_string());
            }
        }
        assert_eq!(paths, expected, "{extra}");
    }
}

#[tokio::test]
async fn an_audiobook_folder_is_filed_with_its_tags_written_and_its_source_removed() {
    let archive = Archive::new(UNNUMBERED).await;
    let source = archive.inbox().join("The Iliad");
    let applied = filed_from(&archive, &source).await;
    let target = archive.root().join(NAME);
    let mut conn = store::acquire(&archive.intake.pool).await.unwrap();
    let file = store::items::get(&mut conn, &applied.item)
        .await
        .unwrap()
        .unwrap()
        .file
        .unwrap();
    let files: Vec<String> = folder::files(&target)
        .unwrap()
        .into_iter()
        .map(|file| file.relative)
        .collect();
    let read = Audiobook.read(&target).unwrap();
    let creator = |name: &str, role| Creator {
        name: name.into(),
        role: Some(role),
        file_as: None,
    };
    assert_eq!(
        (
            applied.file.as_deref(),
            source.exists(),
            archive.files(),
            files,
            (file.format.as_str(), file.partial_md5, file.audio),
            file.sha256 == digest::content_sha256(&target).unwrap(),
            (read.title.as_deref(), read.creators, read.genre.as_deref()),
        ),
        (
            Some(NAME),
            false,
            vec![NAME.to_owned()],
            vec![
                "CD1/01.mp3".to_owned(),
                "CD2/01.m4a".to_owned(),
                "cover.jpg".to_owned()
            ],
            (
                "audiobook",
                None,
                Some(AudioSummary {
                    tracks: 2,
                    duration_seconds: 3,
                })
            ),
            true,
            (
                Some("The Iliad"),
                vec![
                    creator("Homer", Role::Author),
                    creator("Derek Jacobi", Role::Narrator)
                ],
                Some("Audiobook")
            ),
        )
    );
}

/// Files the Iliad folder at `source`.
async fn filed_from(archive: &Archive, source: &Path) -> Applied {
    iliad_folder(source);
    let id = recorded(archive, &[source.to_owned()]).await;
    edit(&archive.intake, id, iliad(ISBN)).await.unwrap();
    applied(archive, id, DuplicateChoice::Skip).await.unwrap()
}

#[tokio::test]
async fn a_single_m4b_is_filed_as_a_folder_that_holds_it() {
    let archive = Archive::new(UNNUMBERED).await;
    let source = archive.inbox().join("iliad.m4b");
    track(&source, "m4b");
    let id = recorded(&archive, &[archive.inbox()]).await;
    edit(&archive.intake, id, iliad(ISBN)).await.unwrap();
    let applied = applied(&archive, id, DuplicateChoice::Skip).await.unwrap();
    let files: Vec<String> = folder::files(&archive.root().join(NAME))
        .unwrap()
        .into_iter()
        .map(|file| file.relative)
        .collect();
    assert_eq!(
        (applied.file.as_deref(), source.exists(), files),
        (Some(NAME), false, vec!["iliad.m4b".to_owned()])
    );
}

#[tokio::test]
async fn a_failure_mid_apply_leaves_the_source_folder_and_the_catalogue_unchanged() {
    for case in ["taken name", "unreadable track"] {
        let archive = Archive::new(UNNUMBERED).await;
        let source = archive.inbox().join("The Iliad");
        iliad_folder(&source);
        if case == "taken name" {
            std::fs::create_dir_all(archive.root().join(NAME)).unwrap();
            std::fs::write(archive.root().join(NAME).join("other.mp3"), "other").unwrap();
        } else {
            std::fs::write(source.join("CD2/02.mp3"), "not audio").unwrap();
        }
        let before = digest::content_sha256(&source).unwrap();
        let id = recorded(&archive, std::slice::from_ref(&source)).await;
        edit(&archive.intake, id, iliad(ISBN)).await.unwrap();
        let failure = match apply(&archive.intake, id, DuplicateChoice::Skip).await {
            Err(IntakeError::Exists { .. }) => "taken name",
            Err(IntakeError::Format { .. }) => "unreadable track",
            other => panic!("{other:?}"),
        };
        let root = if case == "taken name" {
            vec![NAME.to_owned()]
        } else {
            vec![]
        };
        assert_eq!(
            (
                failure,
                digest::content_sha256(&source).unwrap() == before,
                archive.files(),
                work_count(&archive).await,
            ),
            (case, true, root, 0),
            "{case}"
        );
    }
}

#[tokio::test]
async fn a_finding_in_any_file_of_the_folder_blocks_the_entry() {
    let archive = Archive::new(INBOX_AUDIOBOOKS).await;
    let source = archive.inbox().join("The Iliad");
    iliad_folder(&source);
    std::fs::write(source.join("CD2/notes.txt"), MALWARE).unwrap();
    let id = recorded(&archive, std::slice::from_ref(&source)).await;
    let identified = identify(&archive.intake, id).await.unwrap();
    let checks = folio::intake::check::status(&archive.intake, &identified)
        .await
        .unwrap();
    edit(&archive.intake, id, iliad(ISBN)).await.unwrap();
    let blocked = apply(&archive.intake, id, DuplicateChoice::Skip).await;
    assert_eq!(
        (
            identified.entry.status,
            checks[0].outcome,
            checks[0].file.as_deref(),
            archive.clamav.scans(),
            matches!(blocked, Err(IntakeError::Blocked { .. })),
            source.exists(),
        ),
        (
            IntakeStatus::Review,
            CheckOutcome::Found,
            Some(source.join("CD2/notes.txt").to_str().unwrap()),
            1,
            true,
            true,
        )
    );
}

#[tokio::test]
async fn an_identical_folder_is_a_duplicate_and_never_filed() {
    let archive = Archive::new(INBOX_AUDIOBOOKS).await;
    let applied = filed(&archive).await;
    let copy = archive.inbox().join("copy");
    std::fs::create_dir_all(&copy).unwrap();
    for file in folder::files(&archive.root().join(applied.file.unwrap())).unwrap() {
        let target = copy.join(&file.relative);
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::copy(&file.path, target).unwrap();
    }
    let id = recorded(&archive, std::slice::from_ref(&copy)).await;
    let identified = identify(&archive.intake, id).await.unwrap();
    let duplicate = proposal_of(identified.entry.proposal).duplicate.unwrap();
    assert_eq!(
        (
            identified.entry.status,
            duplicate.item,
            duplicate.identical,
            copy.exists(),
        ),
        (IntakeStatus::Rejected, applied.item, true, true)
    );
}

#[tokio::test]
async fn another_audiobook_of_the_edition_is_skipped_replaced_or_kept_beside_it() {
    let cases = [
        (DuplicateChoice::Skip, 1, 0),
        (DuplicateChoice::Replace, 1, 1),
        (DuplicateChoice::KeepBoth, 2, 0),
    ];
    for (choice, folders, trashed) in cases {
        let archive = Archive::new(INBOX_AUDIOBOOKS).await;
        let first = filed(&archive).await;
        let other = archive.inbox().join("Another Reading");
        track(&other.join("01.flac"), "flac");
        let outcome = file_folder(&archive, &other, choice).await.unwrap();
        let mut conn = store::acquire(&archive.intake.pool).await.unwrap();
        let first_file = store::items::get(&mut conn, &first.item)
            .await
            .unwrap()
            .unwrap()
            .file
            .map(|file| file.path);
        let (skipped, replaced) = match &outcome {
            ApplyOutcome::Skipped(skipped) => (Some(skipped.duplicate_of.clone()), None),
            ApplyOutcome::Applied(applied) => (None, applied.replaced.clone()),
        };
        assert_eq!(
            (
                archive.files().len(),
                archive.trash.names().len(),
                skipped.is_some(),
                replaced == first.file,
                first_file.is_some(),
                other.exists(),
            ),
            (
                folders,
                trashed,
                choice == DuplicateChoice::Skip,
                choice == DuplicateChoice::Replace,
                true,
                choice == DuplicateChoice::Skip,
            ),
            "{choice:?}"
        );
    }
}

#[tokio::test]
async fn deleting_an_audiobook_moves_its_folder_to_the_trash() {
    for route in ["items", "works"] {
        let archive = Archive::new(INBOX_AUDIOBOOKS).await;
        let applied = filed(&archive).await;
        let id = match route {
            "items" => applied.item.0.clone(),
            _ => applied.work.0.to_string(),
        };
        let (status, _) = call(&archive, "DELETE", &format!("/api/{route}/{id}"), None).await;
        assert_eq!(
            (status, archive.files(), archive.trash.names()),
            (
                StatusCode::NO_CONTENT,
                Vec::<String>::new(),
                vec![applied.file.clone().unwrap()]
            ),
            "{route}"
        );
    }
}

#[tokio::test]
async fn the_work_page_counts_the_tracks_and_open_and_download_serve_the_folder() {
    let archive = Archive::new(UNNUMBERED).await;
    let applied = filed(&archive).await;
    let ItemId(item) = &applied.item;
    let (_, page) = call(
        &archive,
        "GET",
        &format!("/api/works/{}/page", applied.work.0),
        None,
    )
    .await;
    let (opened, _) = call(&archive, "POST", &format!("/api/items/{item}/open"), None).await;
    let (status, headers, body) = send(
        archive.ui(),
        request("GET", &format!("/files/{item}?download=1"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(body.to_vec())).unwrap();
    let entries: Vec<String> = (0..zip.len())
        .map(|index| zip.by_index(index).unwrap().name().unwrap().into_owned())
        .collect();
    let header = |name: header::HeaderName| {
        headers
            .get(name)
            .map(|value| value.to_str().unwrap().to_owned())
    };
    assert_eq!(
        (
            page["editions"][0]["items"][0]["file"]["audio"].clone(),
            opened,
            archive.opened.paths(),
            status,
            header(header::CONTENT_TYPE).as_deref(),
            header(header::CONTENT_DISPOSITION).is_some_and(
                |value| value.starts_with(&format!("attachment; filename=\"{NAME}.zip\""))
            ),
            entries,
        ),
        (
            json!({"tracks": 2, "duration_seconds": 3}),
            StatusCode::NO_CONTENT,
            vec![archive.root().join(NAME)],
            StatusCode::OK,
            Some("application/zip"),
            true,
            vec![
                format!("{NAME}/CD1/01.mp3"),
                format!("{NAME}/CD2/01.m4a"),
                format!("{NAME}/cover.jpg"),
            ],
        )
    );
}

#[tokio::test]
async fn an_audiobook_serves_the_cover_that_its_files_embed() {
    use lofty::config::WriteOptions;
    use lofty::file::TaggedFileExt;
    use lofty::picture::{MimeType, Picture, PictureType};
    use lofty::tag::{Tag, TagExt};

    let jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10];
    let archive = Archive::new(INBOX_AUDIOBOOKS).await;
    let source = archive.inbox().join("The Iliad");
    iliad_folder(&source);
    let tagged = source.join("CD2/01.m4a");
    let file = lofty::read_from_path(&tagged).unwrap();
    let mut tag = Tag::new(file.primary_tag_type());
    tag.push_picture(
        Picture::unchecked(jpeg.clone())
            .pic_type(PictureType::CoverFront)
            .mime_type(MimeType::Jpeg)
            .build(),
    );
    tag.save_to_path(&tagged, WriteOptions::default()).unwrap();
    let id = recorded(&archive, std::slice::from_ref(&source)).await;
    edit(&archive.intake, id, iliad(ISBN)).await.unwrap();
    let applied = applied(&archive, id, DuplicateChoice::Skip).await.unwrap();
    let (status, headers, body) = send(
        archive.ui(),
        request("GET", &format!("/api/editions/{}/cover", applied.edition.0))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    let (_, rows) = call(&archive, "GET", "/api/library/works", None).await;
    assert_eq!(
        (
            status,
            headers
                .get(header::CONTENT_TYPE)
                .map(|value| value.to_str().unwrap().to_owned()),
            body.to_vec(),
            rows["entries"][0]["cover"].clone(),
            rows["entries"][0]["badges"].clone(),
        ),
        (
            StatusCode::OK,
            Some("image/jpeg".to_owned()),
            jpeg,
            json!(applied.edition.0),
            json!(["audiobook"]),
        )
    );
}
