use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::Path;

use sqlx::SqlitePool;
use time::OffsetDateTime;

use super::Context;
use super::error::Error;
use crate::checks::malware::{self, Probe};
use crate::core::config::Config;
use crate::core::report::report;
use crate::formats::{digest, folder};
use crate::store::{self, items};

/// Checks that the configuration is valid, that the archive root exists, that the database
/// opens and migrates, that the files in the archive root match the recorded files, and, with
/// the malware check enabled, that clamscan runs, whether clamd answers, and how old the
/// signatures are, printing one line per check and per file that fails. Any failed check makes
/// the command fail; a warning does not.
///
/// # Errors
///
/// Returns [`Error::Unhealthy`] when a check fails, and [`Error::Stdout`] when writing fails.
pub async fn run(context: &Context, out: &mut impl Write) -> Result<(), Error> {
    let mut checks = Checks { out, failed: 0 };
    let config = match Config::load(&context.config_path, &context.dirs) {
        Ok(config) => {
            checks.pass("config", &context.config_path)?;
            config
        }
        Err(error) => {
            checks.fail("config", &context.config_path, &report(&error))?;
            return Err(Error::Unhealthy {
                failed: checks.failed,
            });
        }
    };
    let root = &config.archive.root;
    if root.is_dir() {
        checks.pass("archive root", root)?;
    } else {
        checks.fail("archive root", root, "is not a directory")?;
    }
    let database = &config.archive.database;
    match store::open(database, false).await {
        Ok(pool) => {
            checks.pass("database", database)?;
            if root.is_dir() {
                check_files(&mut checks, &pool, &config).await?;
            }
            pool.close().await;
        }
        Err(error) => checks.fail("database", database, &report(&error))?,
    }
    check_clamav(&mut checks, context, &config)?;
    match checks.failed {
        0 => Ok(()),
        failed => Err(Error::Unhealthy { failed }),
    }
}

/// Reports each recorded file or audiobook folder that is missing or whose size or SHA-256
/// differs from its record, and each file or folder at the top of the archive root without a
/// record. Hidden names and the database's own files are not items.
async fn check_files<W: Write>(
    checks: &mut Checks<'_, W>,
    pool: &SqlitePool,
    config: &Config,
) -> Result<(), Error> {
    let root = &config.archive.root;
    let failed_before = checks.failed;
    let recorded = items::files(pool).await?;
    let mut names: HashSet<OsString> = HashSet::new();
    for (id, file) in &recorded {
        names.insert(OsString::from(&file.path));
        let path = root.join(&file.path);
        let Ok(size) = content_size(&path) else {
            checks.fail(
                "file",
                &path,
                &format!("recorded for item {} and missing", id.0),
            )?;
            continue;
        };
        if size != file.byte_size {
            let reason = format!("{size} bytes, recorded as {}", file.byte_size);
            checks.fail("file", &path, &reason)?;
        } else if digest::content_sha256(&path).ok().as_deref() != Some(file.sha256.as_str()) {
            checks.fail("file", &path, "its SHA-256 differs from the record")?;
        }
    }
    let database = config.archive.database.file_name().map(OsString::from);
    let entries = fs::read_dir(root).map_err(|source| Error::Read {
        path: root.clone(),
        source,
    })?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let own = database.as_ref().is_some_and(|database| {
            let database = database.to_string_lossy();
            let name = name.to_string_lossy();
            name == database
                || name
                    .strip_prefix(database.as_ref())
                    .is_some_and(|rest| ["-wal", "-shm", "-journal"].contains(&rest))
        });
        let hidden = name.to_string_lossy().starts_with('.');
        let item = entry
            .file_type()
            .is_ok_and(|kind| kind.is_file() || kind.is_dir());
        if !hidden && !own && !names.contains(&name) && item {
            checks.fail("file", &entry.path(), "not recorded")?;
        }
    }
    if checks.failed == failed_before {
        checks.pass("files", root)?;
    }
    Ok(())
}

/// The size of a file, or the total size of the files of a folder.
fn content_size(path: &Path) -> std::io::Result<u64> {
    let metadata = fs::metadata(path)?;
    if metadata.is_dir() {
        folder::size(&folder::files(path)?)
    } else {
        Ok(metadata.len())
    }
}

/// Reports `ClamAV`'s version, whether clamd answers, and the age of its signatures, or that the
/// malware check is disabled.
fn check_clamav<W: Write>(
    checks: &mut Checks<'_, W>,
    context: &Context,
    config: &Config,
) -> Result<(), Error> {
    let settings = config.checks.malware;
    if !settings.enabled {
        return checks.line("skip", "malware", "checks.malware.enabled is false");
    }
    let runner = context.services.runner.as_ref();
    for probe in malware::probe(runner, settings, OffsetDateTime::now_utc()) {
        match probe {
            Probe::Ok(name, detail) => checks.line("ok", name, &detail)?,
            Probe::Warning(name, detail) => checks.line("warn", name, &detail)?,
            Probe::Failure(name, detail) => {
                checks.failed += 1;
                checks.line("fail", name, &detail)?;
            }
        }
    }
    Ok(())
}

struct Checks<'a, W> {
    out: &'a mut W,
    failed: usize,
}

impl<W: Write> Checks<'_, W> {
    fn pass(&mut self, check: &str, path: &Path) -> Result<(), Error> {
        writeln!(self.out, "ok    {check} {}", path.display()).map_err(Error::Stdout)
    }

    fn fail(&mut self, check: &str, path: &Path, reason: &str) -> Result<(), Error> {
        self.failed += 1;
        writeln!(self.out, "fail  {check} {}: {reason}", path.display()).map_err(Error::Stdout)
    }

    fn line(&mut self, status: &str, check: &str, detail: &str) -> Result<(), Error> {
        writeln!(self.out, "{status:<5} {check} {detail}").map_err(Error::Stdout)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::testing::{Clamav, NoTrash};
    use crate::core::model::edition::Edition;
    use crate::core::model::item::{Item, ItemFile, ItemKind};
    use crate::core::model::work::{Work, WorkType};
    use crate::core::paths::Dirs;
    use crate::store::{editions, works};

    async fn record(pool: &SqlitePool, config: &Config, name: &str, content: &str) {
        let path = config.archive.root.join(name);
        fs::write(&path, content).unwrap();
        let file = ItemFile {
            path: name.to_owned(),
            format: "pdf".into(),
            byte_size: 4,
            sha256: digest::sha256(&path).unwrap(),
            partial_md5: Some(digest::partial_md5(&path).unwrap()),
            audio: None,
        };
        record_item(pool, config, &file).await;
    }

    /// Records an audiobook whose folder in the archive root is `name`, with `files`.
    async fn record_folder(pool: &SqlitePool, config: &Config, name: &str, files: &[(&str, &str)]) {
        let path = config.archive.root.join(name);
        for (relative, content) in files {
            let file = path.join(relative);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, content).unwrap();
        }
        let file = ItemFile {
            path: name.to_owned(),
            format: "audiobook".into(),
            byte_size: folder::size(&folder::files(&path).unwrap()).unwrap(),
            sha256: digest::content_sha256(&path).unwrap(),
            partial_md5: None,
            audio: Some(crate::core::model::item::AudioSummary {
                tracks: 2,
                duration_seconds: 60,
            }),
        };
        record_item(pool, config, &file).await;
    }

    async fn record_item(pool: &SqlitePool, config: &Config, file: &ItemFile) {
        let mut conn = store::acquire(pool).await.unwrap();
        let fields = &config.fields;
        let name = &file.path;
        let work = works::create(&mut conn, fields, &Work::new(name, WorkType::Monograph))
            .await
            .unwrap();
        let edition = editions::create(&mut conn, fields, &Edition::new(work, name))
            .await
            .unwrap();
        let item = Item {
            edition,
            part: None,
            kind: ItemKind::File,
            fields: serde_json::Map::new(),
            notes: None,
        };
        let item = items::create(&mut conn, fields, &item).await.unwrap();
        items::set_file(&mut *conn, &item, file).await.unwrap();
    }

    fn context(dir: &Path, config_path: std::path::PathBuf, clamav: Clamav) -> Context {
        Context {
            dirs: Dirs {
                home: dir.display().to_string(),
                config: dir.join("config"),
                data: dir.join("data"),
                state: dir.join("state"),
            },
            config_path,
            endpoints: crate::sources::Endpoints::default(),
            services: crate::intake::Services {
                runner: std::sync::Arc::new(clamav),
                trash: std::sync::Arc::new(NoTrash),
            },
        }
    }

    #[tokio::test]
    async fn doctor_reports_clamav_or_that_the_malware_check_is_disabled() {
        let old = Clamav {
            version: Some("ClamAV 1.5.4/28194/Tue Nov 24 22:26:59 2026\n".into()),
        };
        let cases: [(&str, Clamav, &[&str], usize); 4] = [
            (
                "",
                Clamav::fresh(),
                &["ok clamscan", "warn clamd", "ok signatures"],
                0,
            ),
            (
                "",
                old,
                &["ok clamscan", "warn clamd", "warn signatures"],
                0,
            ),
            ("", Clamav { version: None }, &["fail clamscan"], 1),
            (
                "[checks.malware]\nenabled = false\n",
                Clamav { version: None },
                &["skip malware"],
                0,
            ),
        ];
        for (extra, clamav, expected, failed) in cases {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().join("books");
            fs::create_dir_all(&root).unwrap();
            let config_path = dir.path().join("config.toml");
            fs::write(
                &config_path,
                format!("[archive]\nroot = \"{}\"\n{extra}", root.display()),
            )
            .unwrap();
            let context = context(dir.path(), config_path, clamav);
            store::open(&context.config().unwrap().archive.database, true)
                .await
                .unwrap()
                .close()
                .await;
            let mut out = Vec::new();
            let result = run(&context, &mut out).await;
            let lines: Vec<String> = String::from_utf8(out)
                .unwrap()
                .lines()
                .skip(4)
                .map(|line| {
                    line.split_whitespace()
                        .take(2)
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .collect();
            assert_eq!(lines, expected, "{extra}");
            match failed {
                0 => assert!(result.is_ok(), "{extra}"),
                failed => assert!(
                    matches!(result, Err(Error::Unhealthy { failed: count }) if count == failed)
                ),
            }
        }
    }

    #[tokio::test]
    async fn doctor_reports_missing_resized_changed_and_unrecorded_files_and_folders() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("books");
        fs::create_dir_all(&root).unwrap();
        let config_path = dir.path().join("config.toml");
        fs::write(
            &config_path,
            format!("[archive]\nroot = \"{}\"\n", root.display()),
        )
        .unwrap();
        let context = context(dir.path(), config_path, Clamav::fresh());
        let config = context.config().unwrap();
        let pool = store::open(&config.archive.database, true).await.unwrap();
        for name in ["kept.pdf", "missing.pdf", "resized.pdf", "changed.pdf"] {
            record(&pool, &config, name, "abcd").await;
        }
        let tracks = [("01.mp3", "one"), ("CD2/01.mp3", "two")];
        for name in ["Kept Book", "Missing Book", "Resized Book", "Changed Book"] {
            record_folder(&pool, &config, name, &tracks).await;
        }
        pool.close().await;
        fs::remove_file(root.join("missing.pdf")).unwrap();
        fs::write(root.join("resized.pdf"), "abcdef").unwrap();
        fs::write(root.join("changed.pdf"), "abce").unwrap();
        fs::remove_dir_all(root.join("Missing Book")).unwrap();
        fs::write(root.join("Resized Book/CD2/02.mp3"), "three").unwrap();
        fs::write(root.join("Changed Book/CD2/01.mp3"), "owt").unwrap();
        fs::create_dir_all(root.join("Unrecorded Book")).unwrap();
        fs::write(root.join("Unrecorded Book/01.mp3"), "one").unwrap();
        fs::write(root.join("unrecorded.epub"), "epub").unwrap();
        fs::create_dir_all(root.join(".folio-staging")).unwrap();

        let mut out = Vec::new();
        let result = run(&context, &mut out).await;
        let failed: Vec<String> = String::from_utf8(out)
            .unwrap()
            .lines()
            .filter(|line| line.starts_with("fail"))
            .map(|line| {
                line.split(": ")
                    .next()
                    .unwrap()
                    .rsplit('/')
                    .next()
                    .unwrap()
                    .to_owned()
            })
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        assert!(matches!(result, Err(Error::Unhealthy { failed: 8 })));
        assert_eq!(
            failed,
            [
                "Changed Book",
                "Missing Book",
                "Resized Book",
                "Unrecorded Book",
                "changed.pdf",
                "missing.pdf",
                "resized.pdf",
                "unrecorded.epub"
            ]
        );
    }
}
