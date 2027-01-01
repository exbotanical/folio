use std::fs;
use std::path::PathBuf;

use assert_cmd::Command;
use tempfile::TempDir;

/// A home directory in which each test runs the binary with only `HOME`, `XDG_CONFIG_HOME`,
/// `XDG_DATA_HOME`, and `PATH`.
struct Fixture {
    home: TempDir,
}

impl Fixture {
    fn new() -> Self {
        Self {
            home: tempfile::tempdir().unwrap(),
        }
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
            .env("PATH", std::env::var_os("PATH").unwrap());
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
        ["ok config", "ok archive", "ok database"]
    );
}

#[test]
fn doctor_reports_each_failed_check() {
    let cases: [(Option<&str>, &[&str]); 3] = [
        (None, &["fail"]),
        (Some("[archive]\nroot = \"relative\""), &["fail"]),
        (
            Some("[archive]\nroot = \"~/missing\""),
            &["ok", "fail", "fail"],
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
    let cases: [(&[&str], bool, i32); 7] = [
        (&["fields"], true, 1),
        (&["--config", "missing.toml", "fields"], true, 1),
        (&["init"], false, 1),
        (&["serve"], true, 2),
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
