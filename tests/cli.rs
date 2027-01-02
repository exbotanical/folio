use std::fs;
use std::path::PathBuf;

use assert_cmd::Command;
use lopdf::content::{Content, Operation};
use lopdf::{Document, Object, Stream, dictionary};
use tempfile::TempDir;

/// A `clamscan` that reports signatures built now and finds nothing.
const CLAMSCAN: &str = "#!/bin/sh\n\
    if [ \"$1\" = --version ]; then\n\
    printf 'ClamAV 1.5.4/28194/%s\\n' \"$(LC_ALL=C date -u '+%a %b %e %H:%M:%S %Y')\"\n\
    fi\n";

/// A `clamdscan` whose clamd does not answer.
const CLAMDSCAN: &str = "#!/bin/sh\nexit 2\n";

/// A home directory in which each test runs the binary with only `HOME`, `XDG_CONFIG_HOME`,
/// `XDG_DATA_HOME`, and `PATH`, whose first folder holds stand-ins for `ClamAV`'s scanners.
struct Fixture {
    home: TempDir,
}

impl Fixture {
    fn new() -> Self {
        use std::os::unix::fs::PermissionsExt;

        let home = tempfile::tempdir().unwrap();
        let bin = home.path().join("bin");
        fs::create_dir(&bin).unwrap();
        for (name, script) in [("clamscan", CLAMSCAN), ("clamdscan", CLAMDSCAN)] {
            let path = bin.join(name);
            fs::write(&path, script).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        Self { home }
    }

    /// The stand-ins' folder, then the test's own `PATH`.
    fn search_path(&self) -> std::ffi::OsString {
        let mut path = self.path("bin").into_os_string();
        path.push(":");
        path.push(std::env::var_os("PATH").unwrap());
        path
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.home.path().join(relative)
    }

    fn folio(&self, args: &[&str]) -> assert_cmd::assert::Assert {
        let mut command = Command::cargo_bin("folio").unwrap();
        command
            .current_dir(self.home.path())
            .env_clear()
            .env("HOME", self.home.path())
            .env("XDG_CONFIG_HOME", self.path("config"))
            .env("XDG_DATA_HOME", self.path("data"))
            .env("PATH", self.search_path());
        // A coverage run sets where the instrumented binary writes its profile.
        if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
            command.env("LLVM_PROFILE_FILE", profile);
        }
        command.args(args).assert()
    }

    fn stdout(&self, args: &[&str]) -> String {
        let output = self.folio(args).success().get_output().stdout.clone();
        String::from_utf8(output).unwrap()
    }
}

#[test]
fn init_writes_the_config_once_and_creates_the_database() {
    let fixture = Fixture::new();
    let config = fixture.path("config/folio/config.toml");
    let database = fixture.path("data/folio/books/catalog.db");
    assert_eq!(
        fixture.stdout(&["init"]),
        format!(
            "wrote {}\ndatabase {}\n",
            config.display(),
            database.display()
        )
    );
    let written = fs::read_to_string(&config).unwrap();
    fs::write(&config, format!("{written}\n")).unwrap();
    assert_eq!(
        fixture.stdout(&["init"]),
        format!(
            "kept {}\ndatabase {}\n",
            config.display(),
            database.display()
        )
    );
    assert_eq!(fs::read_to_string(&config).unwrap(), format!("{written}\n"));
    assert!(database.is_file());
}

#[test]
fn doctor_passes_after_init() {
    let fixture = Fixture::new();
    fixture.folio(&["init"]).success();
    let out = fixture.stdout(&["doctor"]);
    assert_eq!(
        out.lines()
            .map(|line| line
                .split_whitespace()
                .take(2)
                .collect::<Vec<_>>()
                .join(" "))
            .collect::<Vec<_>>(),
        [
            "ok config",
            "ok archive",
            "ok database",
            "ok files",
            "ok clamscan",
            "warn clamd",
            "ok signatures"
        ]
    );
}

#[test]
fn doctor_reports_each_failed_check() {
    let cases: [(Option<&str>, &[&str]); 3] = [
        (None, &["fail"]),
        (Some("[archive]\nroot = \"relative\""), &["fail"]),
        (
            Some("[archive]\nroot = \"~/missing\""),
            &["ok", "fail", "fail", "ok", "warn", "ok"],
        ),
    ];
    for (config, expected) in cases {
        let fixture = Fixture::new();
        if let Some(config) = config {
            fs::create_dir_all(fixture.path("config/folio")).unwrap();
            fs::write(fixture.path("config/folio/config.toml"), config).unwrap();
        }
        let output = fixture
            .folio(&["doctor"])
            .code(1)
            .get_output()
            .stdout
            .clone();
        let statuses: Vec<String> = String::from_utf8(output)
            .unwrap()
            .lines()
            .map(|line| line.split_whitespace().next().unwrap().to_owned())
            .collect();
        assert_eq!(statuses, expected, "{config:?}");
    }
}

#[test]
fn fields_lists_the_default_copy_fields() {
    let fixture = Fixture::new();
    fixture.folio(&["init"]).success();
    let names: Vec<String> = fixture
        .stdout(&["fields"])
        .lines()
        .map(|line| line.split_whitespace().next().unwrap().to_owned())
        .collect();
    assert_eq!(
        names,
        [
            "NAME",
            "condition",
            "jacket_condition",
            "binding",
            "acquired_at",
            "acquired_from",
            "price",
            "signed",
            "inscribed",
            "provenance",
            "copy_number",
        ]
    );
}

#[test]
fn genres_apply_reads_an_initialized_database() {
    let fixture = Fixture::new();
    fixture.folio(&["genres", "apply"]).code(1).stdout("");
    fixture.folio(&["init"]).success();
    assert_eq!(
        fixture.stdout(&["genres", "apply"]),
        "0 works: 0 rule subjects, 0 forms changed\n"
    );
}

#[test]
fn retitle_reads_an_initialized_database() {
    let fixture = Fixture::new();
    fixture.folio(&["retitle"]).code(1).stdout("");
    fixture.folio(&["init"]).success();
    assert_eq!(
        (
            fixture.stdout(&["retitle"]),
            fixture.stdout(&["retitle", "--apply"]),
        ),
        (
            "0 works, 0 changes to apply with --apply\n".to_owned(),
            "0 works, 0 changes applied\n".to_owned(),
        )
    );
}

#[test]
fn an_explicit_config_replaces_the_default_file() {
    let fixture = Fixture::new();
    let explicit = fixture.path("elsewhere.toml");
    fs::write(
        &explicit,
        "[[fields]]\nname = \"shelfmark\"\napplies_to = \"item\"\ntype = \"text\"\n",
    )
    .unwrap();
    let out = fixture.stdout(&["--config", explicit.to_str().unwrap(), "fields"]);
    assert_eq!(out.lines().count(), 2);
    assert!(out.contains("shelfmark"));
}

#[test]
fn failures_exit_with_status_1_and_usage_errors_with_status_2() {
    let cases: [(&[&str], bool, i32); 10] = [
        (&["fields"], true, 1),
        (&["--config", "missing.toml", "fields"], true, 1),
        (&["init"], false, 1),
        (&["serve"], true, 1),
        (&["import"], true, 2),
        (&["kosync"], true, 2),
        (&["kosync", "add-user"], true, 2),
        (&["genres"], true, 2),
        (&["fields", "--json"], true, 2),
        (&[], true, 2),
    ];
    for (args, home, code) in cases {
        let fixture = Fixture::new();
        let mut command = Command::cargo_bin("folio").unwrap();
        command
            .current_dir(fixture.home.path())
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap());
        if home {
            command.env("HOME", fixture.home.path());
        }
        if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
            command.env("LLVM_PROFILE_FILE", profile);
        }
        command.args(args).assert().code(code).stdout("");
    }
}

/// Writes a one-page PDF whose `/Info` has the title and the author.
fn write_pdf(path: &std::path::Path, title: &str, author: &str) {
    let mut document = Document::with_version("1.7");
    let pages = document.new_object_id();
    let content = Content {
        operations: vec![Operation::new("BT", vec![]), Operation::new("ET", vec![])],
    };
    let contents = document.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
    let page = document.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages, "Contents" => contents,
    });
    document.objects.insert(
        pages,
        Object::Dictionary(dictionary! {
            "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        }),
    );
    let catalog = document.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    document.trailer.set("Root", catalog);
    let info = document.add_object(dictionary! {
        "Title" => Object::string_literal(title),
        "Author" => Object::string_literal(author),
    });
    document.trailer.set("Info", info);
    document.save(path).unwrap();
}

/// A fixture whose configuration disables every source, so that no command reaches the network.
fn offline() -> Fixture {
    let fixture = Fixture::new();
    fs::create_dir_all(fixture.path("config/folio")).unwrap();
    fs::write(
        fixture.path("config/folio/config.toml"),
        "[sources]\nopenlibrary.enabled = false\nloc.enabled = false\n\
         locnames.enabled = false\nwikidata.enabled = false\n",
    )
    .unwrap();
    fixture.folio(&["init"]).success();
    fixture
}

#[test]
fn import_records_identifies_and_prints_each_new_file_once() {
    let fixture = offline();
    let inbox = fixture.path("inbox");
    fs::create_dir_all(&inbox).unwrap();
    let book = inbox.join("decline.pdf");
    write_pdf(&book, "The Decline of the West", "Oswald Spengler");
    fs::write(inbox.join("notes.txt"), "not a book").unwrap();
    assert_eq!(
        fixture.stdout(&["import", "--apply", inbox.to_str().unwrap()]),
        format!(
            "1 {}\n  review 0.00 Oswald Spengler - The Decline of the West\n",
            book.display()
        )
    );
    assert_eq!(fixture.stdout(&["import", "inbox"]), "no new files\n");
    assert!(book.exists());
}

#[test]
fn kosync_add_user_stores_the_key_of_the_password_from_standard_input() {
    let fixture = offline();
    let add = |name: &str, input: &str| {
        let mut command = Command::cargo_bin("folio").unwrap();
        command
            .current_dir(fixture.home.path())
            .env_clear()
            .env("HOME", fixture.home.path())
            .env("XDG_CONFIG_HOME", fixture.path("config"))
            .env("XDG_DATA_HOME", fixture.path("data"));
        if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
            command.env("LLVM_PROFILE_FILE", profile);
        }
        command
            .args(["kosync", "add-user", name])
            .write_stdin(input)
            .assert()
    };
    add("reader", "secret\n").success().stdout("added reader\n");
    add("reader", "other\n").code(1);
    add("other", "\n").code(1);
    add("a:b", "secret\n").code(1);
    let database = fixture.path("data/folio/books/catalog.db");
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let key = runtime.block_on(async {
        let pool = folio::store::open(&database, false).await.unwrap();
        folio::store::kosync::password_hash(&pool, "reader")
            .await
            .unwrap()
    });
    assert_eq!(key.as_deref(), Some("5ebe2294ecd0e0f08eab7690d2a6ee69"));
}

#[test]
fn openapi_prints_the_document_of_every_api_route() {
    let fixture = Fixture::new();
    let document: serde_json::Value = serde_json::from_str(&fixture.stdout(&["openapi"])).unwrap();
    let paths: Vec<&String> = document["paths"].as_object().unwrap().keys().collect();
    assert!(
        paths.iter().all(|path| path.starts_with("/api/")),
        "{paths:?}"
    );
    assert_eq!(paths.len(), 48);
}

#[test]
fn the_committed_openapi_document_is_the_one_that_openapi_prints() {
    let committed =
        fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/web/openapi.json")).unwrap();
    let printed = Fixture::new().stdout(&["openapi"]);
    assert!(
        printed == committed,
        "web/openapi.json differs from the document; write it with `folio openapi > web/openapi.json`"
    );
}

#[test]
fn doctor_reports_a_file_in_the_archive_without_a_record() {
    let fixture = offline();
    let stray = fixture.path("data/folio/books/stray.pdf");
    fs::write(&stray, "%PDF-1.7").unwrap();
    fs::write(fixture.path("data/folio/books/.hidden"), "").unwrap();
    let output = fixture
        .folio(&["doctor"])
        .code(1)
        .get_output()
        .stdout
        .clone();
    let lines: Vec<String> = String::from_utf8(output)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect();
    assert!(lines.contains(&format!("fail  file {}: not recorded", stray.display())));
}
