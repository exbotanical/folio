use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::Path;

use sqlx::SqlitePool;

use super::Context;
use super::error::Error;
use crate::core::config::Config;
use crate::core::report::report;
use crate::formats::digest;
use crate::store::{self, items};

/// Checks that the configuration is valid, that the archive root exists, that the database
/// opens and migrates, and that the files in the archive root match the recorded files, printing
/// one line per check and per file that fails. Any failed check makes the command fail.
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
    match checks.failed {
        0 => Ok(()),
        failed => Err(Error::Unhealthy { failed }),
    }
}

/// Reports each recorded file that is missing or whose size or SHA-256 differs from its record,
/// and each file at the top of the archive root without a record. Hidden files and the
/// database's own files are not items.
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
        let Ok(metadata) = fs::metadata(&path) else {
            checks.fail(
                "file",
                &path,
                &format!("recorded for item {} and missing", id.0),
            )?;
            continue;
        };
        if metadata.len() != file.byte_size {
            let reason = format!("{} bytes, recorded as {}", metadata.len(), file.byte_size);
            checks.fail("file", &path, &reason)?;
        } else if digest::sha256(&path).ok().as_deref() != Some(file.sha256.as_str()) {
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
        if !hidden && !own && !names.contains(&name) && entry.path().is_file() {
            checks.fail("file", &entry.path(), "not recorded")?;
        }
    }
    if checks.failed == failed_before {
        checks.pass("files", root)?;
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::edition::Edition;
    use crate::core::model::item::{Item, ItemFile, ItemKind};
    use crate::core::model::work::{Work, WorkType};
    use crate::core::paths::Dirs;
    use crate::store::{editions, works};

    async fn record(pool: &SqlitePool, config: &Config, name: &str, content: &str) {
        let mut conn = store::acquire(pool).await.unwrap();
        let fields = &config.fields;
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
        let path = config.archive.root.join(name);
        fs::write(&path, content).unwrap();
        let file = ItemFile {
            path: name.to_owned(),
            format: "pdf".into(),
            byte_size: 4,
            sha256: digest::sha256(&path).unwrap(),
            partial_md5: digest::partial_md5(&path).unwrap(),
        };
        items::set_file(&mut *conn, &item, &file).await.unwrap();
    }

    #[tokio::test]
    async fn doctor_reports_missing_resized_and_changed_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("books");
        fs::create_dir_all(&root).unwrap();
        let config_path = dir.path().join("config.toml");
        fs::write(
            &config_path,
            format!("[archive]\nroot = \"{}\"\n", root.display()),
        )
        .unwrap();
        let context = Context {
            dirs: Dirs {
                home: dir.path().display().to_string(),
                config: dir.path().join("config"),
                data: dir.path().join("data"),
            },
            config_path,
            endpoints: crate::sources::Endpoints::default(),
        };
        let config = context.config().unwrap();
        let pool = store::open(&config.archive.database, true).await.unwrap();
        for name in ["kept.pdf", "missing.pdf", "resized.pdf", "changed.pdf"] {
            record(&pool, &config, name, "abcd").await;
        }
        pool.close().await;
        fs::remove_file(root.join("missing.pdf")).unwrap();
        fs::write(root.join("resized.pdf"), "abcdef").unwrap();
        fs::write(root.join("changed.pdf"), "abce").unwrap();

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
            .collect();
        assert!(matches!(result, Err(Error::Unhealthy { failed: 3 })));
        assert_eq!(failed, ["changed.pdf", "missing.pdf", "resized.pdf"]);
    }
}
