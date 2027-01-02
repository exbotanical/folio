//! Fixtures that the integration tests share: a temporary archive with its configuration and
//! catalogue, the recorded source responses served by a mock server, and small book files.

use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, Request, StatusCode, header};
use folio::core::config::Config;
use folio::core::model::intake::IntakeId;
use folio::core::paths::Dirs;
use folio::desktop::Launcher;
use folio::formats::Registry;
use folio::intake::apply::{Applied, ApplyOutcome, DuplicateChoice, apply};
use folio::intake::{Intake, IntakeError, Services};
use folio::interfaces::web::{capture_router, ui_router};
use folio::process::{Output, Runner};
use folio::sources::{Endpoints, Sources};
use folio::store;
use folio::trash::{Trash, TrashError};
use http_body_util::BodyExt;
use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, Stream, dictionary};
use serde_json::{Value, json};
use tempfile::TempDir;
use tower::ServiceExt;
use wiremock::matchers::{path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

pub const ISBN: &str = "9780195066340";
pub const UI: &str = "127.0.0.1:8350";
pub const CAPTURE: &str = "127.0.0.1:8351";

/// A launcher that records the paths it is asked to open and starts nothing.
#[derive(Debug, Default)]
pub struct Opened(Mutex<Vec<PathBuf>>);

impl Opened {
    pub fn paths(&self) -> Vec<PathBuf> {
        self.0.lock().unwrap().clone()
    }
}

impl Launcher for Opened {
    fn open(&self, path: &Path) -> std::io::Result<()> {
        self.0.lock().unwrap().push(path.to_owned());
        Ok(())
    }
}

/// The content that the stand-in `ClamAV` reports as malware.
pub const MALWARE: &str = "FOLIO-TEST-MALWARE";

/// How the stand-in `ClamAV` behaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scanner {
    /// clamscan with fresh signatures finds each listed file that contains [`MALWARE`].
    Working,
    /// clamscan scans as [`Scanner::Working`] does with signatures built in 2026.
    Old,
    /// clamscan is not installed.
    Missing,
}

/// A `ClamAV` that never runs: clamd does not answer, and clamscan answers as [`Scanner`] says,
/// counting the scans it is asked for.
#[derive(Debug)]
pub struct Clamav {
    pub scanner: Mutex<Scanner>,
    pub scans: AtomicUsize,
}

impl Clamav {
    pub fn set(&self, scanner: Scanner) {
        *self.scanner.lock().unwrap() = scanner;
    }

    pub fn scans(&self) -> usize {
        self.scans.load(Ordering::SeqCst)
    }
}

impl Runner for Clamav {
    fn run(&self, program: &str, args: &[OsString]) -> std::io::Result<Output> {
        if program != "clamscan" || *self.scanner.lock().unwrap() == Scanner::Missing {
            return Err(std::io::ErrorKind::NotFound.into());
        }
        if args.first().is_some_and(|arg| arg == "--version") {
            let built = match *self.scanner.lock().unwrap() {
                Scanner::Old => "Tue Nov 24 22:26:59 2026".to_owned(),
                _ => time::OffsetDateTime::now_utc()
                    .format(time::macros::format_description!(
                        "[weekday repr:short] [month repr:short] [day padding:space] [hour]:[minute]:[second] [year]"
                    ))
                    .unwrap(),
            };
            return Ok(Output {
                status: Some(0),
                stdout: format!("ClamAV 1.5.4/28194/{built}\n").into_bytes(),
                stderr: Vec::new(),
            });
        }
        self.scans.fetch_add(1, Ordering::SeqCst);
        let list = args
            .iter()
            .find_map(|arg| {
                arg.to_str()?
                    .strip_prefix("--file-list=")
                    .map(PathBuf::from)
            })
            .unwrap();
        let mut found = String::new();
        for path in std::fs::read_to_string(list)?.lines() {
            let infected = std::fs::read(path).is_ok_and(|bytes| {
                bytes
                    .windows(MALWARE.len())
                    .any(|w| w == MALWARE.as_bytes())
            });
            if infected {
                found.push_str(path);
                found.push_str(": Eicar-Test-Signature FOUND\n");
            }
        }
        Ok(Output {
            status: Some(i32::from(!found.is_empty())),
            stdout: found.into_bytes(),
            stderr: Vec::new(),
        })
    }
}

/// A Trash in a temporary folder that moves each file into its `files` folder, or fails every
/// move while `failing` is set.
#[derive(Debug)]
pub struct TempTrash {
    pub files: PathBuf,
    pub failing: AtomicBool,
}

impl TempTrash {
    /// The names of the files in the Trash, in order.
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.files)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

impl Trash for TempTrash {
    fn trash(&self, paths: &[PathBuf]) -> Result<(), TrashError> {
        for path in paths {
            let failed = |source: Box<dyn std::error::Error + Send + Sync>| TrashError {
                path: path.clone(),
                source,
            };
            if self.failing.load(Ordering::SeqCst) {
                return Err(failed("the Trash refuses".into()));
            }
            let name = path.file_name().unwrap();
            std::fs::rename(path, self.files.join(name)).map_err(|error| failed(error.into()))?;
        }
        Ok(())
    }
}

/// An archive in a temporary folder: its root, an inbox, a capture folder, and the catalogue,
/// with the sources pointed at a mock server, a stand-in `ClamAV`, and a temporary Trash.
pub struct Archive {
    pub dir: TempDir,
    pub intake: Arc<Intake>,
    pub server: MockServer,
    pub opened: Arc<Opened>,
    pub clamav: Arc<Clamav>,
    pub trash: Arc<TempTrash>,
}

/// The intake switches of an archive whose tests run each intake step themselves, and whose
/// inbox scan records a file as soon as it is written.
const MANUAL: &str = "watch = false\nauto_apply = false\nsettle_seconds = 0";

impl Archive {
    /// An archive whose configuration file has `extra` appended to the paths, and whose intake
    /// runs only when a test asks for each step.
    pub async fn new(extra: &str) -> Self {
        Self::build("inbox", MANUAL, extra, "https://covers.test").await
    }

    /// An archive as [`Archive::new`] makes it whose inbox pattern is `inbox` below the archive's
    /// folder.
    pub async fn with_inbox(inbox: &str, extra: &str) -> Self {
        Self::build(inbox, MANUAL, extra, "https://covers.test").await
    }

    /// An archive with `intake.watch` and `intake.auto_apply` on.
    pub async fn automated(extra: &str) -> Self {
        Self::build(
            "inbox",
            "watch = true\nauto_apply = true\nsettle_seconds = 0",
            extra,
            "https://covers.test",
        )
        .await
    }

    /// An archive whose inbox scan records a file once it has stayed unchanged for 30 seconds,
    /// and whose intake runs only when a test asks for each step.
    pub async fn settling(extra: &str) -> Self {
        Self::build(
            "inbox",
            "watch = false\nauto_apply = false\nsettle_seconds = 30",
            extra,
            "https://covers.test",
        )
        .await
    }

    /// An archive whose configuration file has `extra` appended and whose Open Library covers
    /// are served under `/covers` of the mock server.
    pub async fn with_covers(extra: &str) -> Self {
        Self::build("inbox", MANUAL, extra, "/covers").await
    }

    /// Builds the archive; `{root}` in `extra` stands for the archive's folder.
    async fn build(inbox: &str, intake: &str, extra: &str, covers: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        for folder in ["books", "inbox", "captures", "trash"] {
            std::fs::create_dir_all(dir.path().join(folder)).unwrap();
        }
        let root = dir.path().display();
        let extra = extra.replace("{root}", &root.to_string());
        let text = format!(
            "[archive]\nroot = \"{root}/books\"\n\n[intake]\ninbox = [\"{root}/{inbox}\"]\n\
             captures = \"{root}/captures\"\n{intake}\n\n{extra}\n"
        );
        let config_path = dir.path().join("config.toml");
        std::fs::write(&config_path, text).unwrap();
        let dirs = Dirs {
            home: dir.path().display().to_string(),
            config: dir.path().join("config"),
            data: dir.path().join("data"),
            state: dir.path().join("state"),
        };
        let config = Config::load(&config_path, &dirs).unwrap();
        let pool = store::open(&config.archive.database, true).await.unwrap();
        store::subjects::sync(&pool, &config.genres).await.unwrap();
        let server = MockServer::start().await;
        let covers = if covers.starts_with('/') {
            format!("{}{covers}", server.uri())
        } else {
            covers.to_owned()
        };
        let endpoints = Endpoints {
            openlibrary: server.uri(),
            covers,
            loc: server.uri(),
            locnames: server.uri(),
            wikidata: server.uri(),
        };
        let sources = Sources::new(&config.sources, &endpoints).unwrap();
        let clamav = Arc::new(Clamav {
            scanner: Mutex::new(Scanner::Working),
            scans: AtomicUsize::new(0),
        });
        let trash = Arc::new(TempTrash {
            files: dir.path().join("trash"),
            failing: AtomicBool::new(false),
        });
        let services = Services {
            runner: clamav.clone(),
            trash: trash.clone(),
        };
        let intake = Arc::new(Intake::new(
            pool,
            config,
            sources,
            Registry::default(),
            services,
        ));
        Self {
            dir,
            intake,
            server,
            opened: Arc::new(Opened::default()),
            clamav,
            trash,
        }
    }

    pub fn root(&self) -> PathBuf {
        self.dir.path().join("books")
    }

    pub fn inbox(&self) -> PathBuf {
        self.dir.path().join("inbox")
    }

    pub fn captures(&self) -> PathBuf {
        self.dir.path().join("captures")
    }

    /// The names of the files in the archive root.
    pub fn files(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.root())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| !name.starts_with("catalog.db"))
            .collect();
        names.sort();
        names
    }

    /// Serves the recorded responses of every source for ISBN 9780195066340.
    pub async fn mount_sources(&self) {
        let routes = [
            (
                "/isbn/9780195066340.json",
                "openlibrary-edition-OL1881063M.json",
            ),
            (
                "/books/OL1881063M.json",
                "openlibrary-edition-OL1881063M.json",
            ),
            ("/works/OL3392002W.json", "openlibrary-work-OL3392002W.json"),
            (
                "/authors/OL555045A.json",
                "openlibrary-author-OL555045A.json",
            ),
        ];
        for (route, file) in routes {
            Mock::given(path(route))
                .respond_with(ResponseTemplate::new(200).set_body_string(fixture(file)))
                .mount(&self.server)
                .await;
        }
        let queries = [
            (
                "query",
                "bath.isbn=9780195066340",
                "loc-sru-isbn-9780195066340.xml",
            ),
            ("format", "json", "wikidata-work-Q854921.json"),
        ];
        for (key, value, file) in queries {
            Mock::given(path("/"))
                .and(query_param(key, value))
                .respond_with(ResponseTemplate::new(200).set_body_string(fixture(file)))
                .mount(&self.server)
                .await;
        }
    }

    pub fn ui(&self) -> Router {
        let launcher: Arc<dyn Launcher> = self.opened.clone();
        ui_router(Arc::clone(&self.intake), launcher, UI.parse().unwrap())
    }

    pub fn capture(&self) -> Router {
        capture_router(Arc::clone(&self.intake), CAPTURE.parse().unwrap())
    }
}

/// Applies the entry with `choice` for a duplicate and returns what it filed, failing the test
/// when the apply skips the entry.
pub async fn applied(
    archive: &Archive,
    id: IntakeId,
    choice: DuplicateChoice,
) -> Result<Applied, IntakeError> {
    match apply(&archive.intake, id, choice).await? {
        ApplyOutcome::Applied(applied) => Ok(applied),
        ApplyOutcome::Skipped(skipped) => panic!("skipped as a duplicate: {skipped:?}"),
    }
}

/// A draft of the abridged Decline of the West.
pub fn draft() -> Value {
    json!({
        "work": {
            "preferred_title": "Untergang des Abendlandes",
            "work_type": "monograph",
            "contributors": [{
                "name": "Oswald Spengler",
                "role": "aut",
                "authorized_name": "Spengler, Oswald, 1880-1936",
            }],
        },
        "edition": {
            "title_proper": "The decline of the West",
            "language": "eng",
            "year": 1991,
            "identifiers": [{"scheme": "isbn13", "value": ISBN}],
        },
        "item": {"kind": "file"},
    })
}

/// Records the inbox's EPUB, gives it the draft, and applies it through the API; returns the
/// apply result.
pub async fn filed(archive: &Archive) -> Value {
    write_epub(&archive.inbox().join("decline.epub"), DECLINE_OPF);
    let (_, scanned) = call(archive, "POST", "/api/intake/scan", None).await;
    let id = scanned["entries"][0].as_i64().unwrap();
    call(
        archive,
        "PUT",
        &format!("/api/intake/{id}/draft"),
        Some(draft()),
    )
    .await;
    let (_, applied) = call(archive, "POST", &format!("/api/intake/{id}/apply"), None).await;
    applied
}

pub const ORIGIN: &str = "http://127.0.0.1:8350";

/// Sends a request with the UI listener's Host and Origin and a JSON body, and returns the
/// status and the JSON response, or `null` for a body that is not JSON.
pub async fn call(
    archive: &Archive,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = request(method, uri).header(header::ORIGIN, ORIGIN);
    let body = match body {
        Some(body) => {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Body::from(body.to_string())
        }
        None => Body::empty(),
    };
    let (status, _, bytes) = send(archive.ui(), builder.body(body).unwrap()).await;
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

/// Creates the resource at `uri` and returns the created view, which must be stored.
pub async fn created(archive: &Archive, uri: &str, body: Value) -> Value {
    let (status, view) = call(archive, "POST", uri, Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{uri}: {view}");
    view
}

/// The name of the entry script of the app built into `web/dist/<app>`; the fonts that both
/// apps bundle have one name in each build.
pub fn hashed_file(app: &str) -> String {
    let directory = format!("{}/web/dist/{app}/assets", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .find(|name| {
            name.starts_with("index-")
                && Path::new(name).extension().and_then(|e| e.to_str()) == Some("js")
        })
        .unwrap()
}

/// The recorded response in `testdata/sources`.
pub fn fixture(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("testdata/sources")
        .join(name);
    std::fs::read_to_string(path).unwrap()
}

/// Sends `request` to `router` and returns the status, the headers, and the body.
pub async fn send(router: Router, request: Request<Body>) -> (StatusCode, HeaderMap, Bytes) {
    let response = router.oneshot(request).await.unwrap();
    let (parts, body) = response.into_parts();
    (
        parts.status,
        parts.headers,
        body.collect().await.unwrap().to_bytes(),
    )
}

/// A request with the Host of the UI listener.
pub fn request(method: &str, uri: &str) -> axum::http::request::Builder {
    Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, UI)
}

pub fn json(body: &Bytes) -> serde_json::Value {
    serde_json::from_slice(body).unwrap()
}

/// Writes a PDF with one page per text and the given `/Info` title and author.
pub fn write_pdf(path: &Path, pages: &[&str], title: Option<&str>, author: Option<&str>) {
    let mut document = Document::with_version("1.7");
    let pages_id = document.new_object_id();
    let font = document.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Courier",
    });
    let resources = document.add_object(dictionary! { "Font" => dictionary! { "F1" => font } });
    let kids: Vec<Object> = pages
        .iter()
        .map(|text| {
            let content = Content {
                operations: vec![
                    Operation::new("BT", vec![]),
                    Operation::new("Tf", vec!["F1".into(), 12.into()]),
                    Operation::new("Td", vec![72.into(), 720.into()]),
                    Operation::new("Tj", vec![Object::string_literal(*text)]),
                    Operation::new("ET", vec![]),
                ],
            };
            let contents =
                document.add_object(Stream::new(Dictionary::new(), content.encode().unwrap()));
            document
                .add_object(dictionary! {
                    "Type" => "Page", "Parent" => pages_id, "Contents" => contents,
                })
                .into()
        })
        .collect();
    let count = i64::try_from(kids.len()).unwrap();
    document.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages", "Kids" => kids, "Count" => count, "Resources" => resources,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        }),
    );
    let catalog = document.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    document.trailer.set("Root", catalog);
    let mut info = Dictionary::new();
    if let Some(title) = title {
        info.set("Title", Object::string_literal(title));
    }
    if let Some(author) = author {
        info.set("Author", Object::string_literal(author));
    }
    let info = document.add_object(info);
    document.trailer.set("Info", info);
    document.save(path).unwrap();
}

/// Adds a signature field whose value is a signature dictionary to the PDF at `path`.
pub fn sign_pdf(path: &Path) {
    let mut document = Document::load(path).unwrap();
    let signature = document.add_object(dictionary! {
        "Type" => "Sig",
        "Filter" => "Adobe.PPKLite",
        "ByteRange" => vec![0.into(), 10.into(), 20.into(), 30.into()],
        "Contents" => Object::String(vec![0; 16], lopdf::StringFormat::Hexadecimal),
    });
    let field = document.add_object(dictionary! { "FT" => "Sig", "V" => signature });
    document
        .catalog_mut()
        .unwrap()
        .set("AcroForm", dictionary! { "Fields" => vec![field.into()] });
    document.save(path).unwrap();
}

/// Encrypts the PDF at `path` with an owner password and an empty user password, which readers
/// open without asking.
pub fn encrypt_pdf(path: &Path) {
    let mut document = Document::load(path).unwrap();
    let id = Object::string_literal("0123456789abcdef");
    document.trailer.set("ID", vec![id.clone(), id]);
    let version = lopdf::EncryptionVersion::V2 {
        document: &document,
        owner_password: "owner",
        user_password: "",
        key_length: 128,
        permissions: lopdf::Permissions::all(),
    };
    let state = lopdf::EncryptionState::try_from(version).unwrap();
    document.encrypt(&state).unwrap();
    document.save(path).unwrap();
}

/// Writes an EPUB whose package metadata is `metadata`, with one chapter.
pub fn write_epub(path: &Path, metadata: &str) {
    let container = r#"<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#;
    let package = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
{metadata}
  </metadata>
  <manifest><item id="c0" href="c0.xhtml" media-type="application/xhtml+xml"/></manifest>
  <spine><itemref idref="c0"/></spine>
</package>"#
    );
    let chapter = "<html xmlns=\"http://www.w3.org/1999/xhtml\"><body><p>text</p></body></html>";
    let mut writer = ZipWriter::new(std::fs::File::create(path).unwrap());
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    writer.start_file("mimetype", stored).unwrap();
    writer.write_all(b"application/epub+zip").unwrap();
    for (name, content) in [
        ("META-INF/container.xml", container),
        ("OEBPS/content.opf", package.as_str()),
        ("OEBPS/c0.xhtml", chapter),
    ] {
        writer
            .start_file(name, SimpleFileOptions::default())
            .unwrap();
        writer.write_all(content.as_bytes()).unwrap();
    }
    writer.finish().unwrap();
}

/// The package metadata of the abridged Decline of the West, as an EPUB embeds it.
pub const DECLINE_OPF: &str = r#"    <dc:identifier id="uid">urn:isbn:9780195066340</dc:identifier>
    <dc:title>The Decline of the West</dc:title>
    <dc:creator>Oswald Spengler</dc:creator>
    <dc:date>1991</dc:date>"#;
