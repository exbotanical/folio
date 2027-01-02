//! The re-evaluation of every archived work by the current title, translation, and genre rules
//! from its stored values and classifications: the editions' titles are normalised, the work's
//! preferred and original titles resolved, each edition's translation status re-decided unless a
//! person set it, the form and rule subjects re-chosen, and each archived file renamed to the
//! standard name of the result. Each work changes in one transaction with its files renamed; a
//! failure restores the names of the work's files and leaves its rows unchanged.

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use sqlx::{SqliteConnection, SqlitePool};

use crate::core::config::Config;
use crate::core::genre::EditionFacts;
use crate::core::model::agent::Agent;
use crate::core::model::edition::{Edition, EditionId};
use crate::core::model::item::{ItemFile, ItemId};
use crate::core::model::role::Role;
use crate::core::model::subject::AssignmentSource;
use crate::core::model::work::{Form, Work, WorkId};
use crate::core::naming;
use crate::core::title::{self, EditionTitle, TitleSources};
use crate::formats::audiobook;
use crate::store::{self, agents, editions, items, subjects, works};

/// A failed re-evaluation.
#[derive(Debug, thiserror::Error)]
pub enum RetitleError {
    #[error(transparent)]
    Store(#[from] store::Error),

    #[error("renaming {from} to {to}")]
    Rename {
        from: PathBuf,
        to: PathBuf,
        source: io::Error,
    },

    #[error("{path} exists, so the file of item {item} keeps its name")]
    Exists { item: String, path: PathBuf },
}

/// One value that the re-evaluation changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// What the value belongs to, such as `work 12` or `item k3f9q2`.
    pub target: String,
    pub field: &'static str,
    pub before: String,
    pub after: String,
}

impl fmt::Display for Change {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: {}: {} -> {}",
            self.target, self.field, self.before, self.after
        )
    }
}

/// The re-evaluated rows of one work and the renames of its files.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub work: WorkId,
    revised: Work,
    editions: Vec<(EditionId, Edition)>,
    renames: Vec<Rename>,
    pub changes: Vec<Change>,
}

/// A file that takes its new standard name.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Rename {
    item: ItemId,
    file: ItemFile,
    to: String,
}

/// The plan of every work whose re-evaluation changes a value, in order of id.
///
/// # Errors
///
/// Returns [`RetitleError::Store`] when a query fails.
pub async fn plan_all(pool: &SqlitePool, config: &Config) -> Result<Vec<Plan>, RetitleError> {
    let mut conn = store::acquire(pool).await?;
    let mut plans = Vec::new();
    for id in works::ids(&mut *conn).await? {
        let plan = plan(&mut conn, config, id).await?;
        if plan.as_ref().is_some_and(|plan| !plan.changes.is_empty()) {
            plans.extend(plan);
        }
    }
    Ok(plans)
}

/// Applies a plan: the work's and editions' rows, its form and rule subjects, and its files'
/// names, in one transaction. A file whose new name exists, or a rename or write that fails,
/// restores the names already changed and leaves the rows unchanged.
///
/// # Errors
///
/// Returns [`RetitleError::Exists`] when a new name is taken, [`RetitleError::Rename`] when a
/// rename fails, and [`RetitleError::Store`] when a write fails.
pub async fn apply(pool: &SqlitePool, config: &Config, plan: &Plan) -> Result<(), RetitleError> {
    let root = &config.archive.root;
    let mut tx = pool.begin().await.map_err(store::Error::from)?;
    works::update(&mut tx, &config.fields, plan.work, &plan.revised).await?;
    for (id, edition) in &plan.editions {
        editions::update(&mut tx, &config.fields, *id, edition).await?;
    }
    subjects::apply_rules(&mut tx, &config.genres, &config.forms, plan.work).await?;
    for rename in &plan.renames {
        let file = ItemFile {
            path: rename.to.clone(),
            ..rename.file.clone()
        };
        items::set_file(&mut *tx, &rename.item, &file).await?;
    }
    let renamed = rename_files(root, &plan.renames)?;
    if let Err(error) = tx.commit().await {
        restore(root, &renamed);
        return Err(store::Error::from(error).into());
    }
    Ok(())
}

/// The re-evaluation of the work `id`, or `None` when no work has the id.
async fn plan(
    conn: &mut SqliteConnection,
    config: &Config,
    id: WorkId,
) -> Result<Option<Plan>, RetitleError> {
    let Some(work) = works::get(&mut *conn, id).await? else {
        return Ok(None);
    };
    let stored = editions::of_work(&mut *conn, id).await?;
    let revised_editions: Vec<(EditionId, Edition)> = stored
        .iter()
        .map(|(edition_id, edition)| {
            (
                *edition_id,
                revised_edition(edition, work.original_language.as_deref()),
            )
        })
        .collect();
    let revised = revised_work(&work, &revised_editions);
    let mut changes = work_changes(id, &work, &revised);
    for ((edition_id, before), (_, after)) in stored.iter().zip(&revised_editions) {
        changes.extend(edition_changes(*edition_id, before, after));
    }
    changes.extend(rule_changes(&mut *conn, config, id, &work).await?);
    let renames = renames(&mut *conn, config, &revised, &revised_editions).await?;
    changes.extend(renames.iter().map(|rename| Change {
        target: format!("item {}", rename.item.0),
        field: "file",
        before: format!("{:?}", rename.file.path),
        after: format!("{:?}", rename.to),
    }));
    Ok(Some(Plan {
        work: id,
        revised,
        editions: revised_editions,
        renames,
        changes,
    }))
}

/// The edition with its titles normalised, its non-filing count counted again when its title
/// changed, and its translation status decided by the rule unless a person set it.
fn revised_edition(edition: &Edition, original_language: Option<&str>) -> Edition {
    let language = edition.language.as_deref();
    let parts = title::normalize(&edition.title_proper, edition.subtitle.as_deref(), language);
    let non_filing = if parts.title == edition.title_proper {
        edition.non_filing
    } else {
        naming::non_filing(&parts.title, language)
    };
    let is_translation = match edition.translation_source {
        AssignmentSource::Manual => edition.is_translation,
        AssignmentSource::Rule => title::is_translation(
            language,
            original_language,
            edition
                .contributions
                .iter()
                .any(|contribution| contribution.role == Role::Translator),
        ),
    };
    Edition {
        title_proper: parts.title,
        subtitle: parts.subtitle,
        non_filing,
        is_translation,
        ..edition.clone()
    }
}

/// The work with its preferred and original titles resolved from its original title, variant
/// titles, and editions. A work stored before original titles were kept has its original-language
/// title as its preferred title, which is read as its original title when the work has an
/// original language and an edition in another language.
fn revised_work(work: &Work, editions: &[(EditionId, Edition)]) -> Work {
    let legacy_original = || {
        let original = work.original_language.as_deref()?;
        editions
            .iter()
            .any(|(_, edition)| {
                edition
                    .language
                    .as_deref()
                    .is_some_and(|language| !title::same_language(language, original))
            })
            .then_some(work.preferred_title.as_str())
    };
    let original_title = work.original_title.as_deref().or_else(legacy_original);
    let titles: Vec<EditionTitle> = editions
        .iter()
        .map(|(_, edition)| EditionTitle {
            title: &edition.title_proper,
            language: edition.language.as_deref(),
            is_translation: edition.is_translation,
        })
        .collect();
    let resolved = title::resolve(&TitleSources {
        original_title,
        original_language: work.original_language.as_deref(),
        variants: &work.titles,
        editions: &titles,
    });
    match resolved {
        Some(titles) => Work {
            preferred_title: titles.preferred,
            original_title: titles.original,
            ..work.clone()
        },
        None => work.clone(),
    }
}

fn work_changes(id: WorkId, before: &Work, after: &Work) -> Vec<Change> {
    let target = format!("work {}", id.0);
    let mut changes = Vec::new();
    push(
        &mut changes,
        &target,
        "preferred title",
        Some(&before.preferred_title),
        Some(&after.preferred_title),
    );
    push(
        &mut changes,
        &target,
        "original title",
        before.original_title.as_ref(),
        after.original_title.as_ref(),
    );
    changes
}

fn edition_changes(id: EditionId, before: &Edition, after: &Edition) -> Vec<Change> {
    let target = format!("edition {}", id.0);
    let mut changes = Vec::new();
    push(
        &mut changes,
        &target,
        "title proper",
        Some(&before.title_proper),
        Some(&after.title_proper),
    );
    push(
        &mut changes,
        &target,
        "subtitle",
        before.subtitle.as_ref(),
        after.subtitle.as_ref(),
    );
    if before.is_translation != after.is_translation {
        let yes_no = |value: bool| if value { "yes" } else { "no" }.to_owned();
        changes.push(Change {
            target,
            field: "translation",
            before: yes_no(before.is_translation),
            after: yes_no(after.is_translation),
        });
    }
    changes
}

/// The changes that the genre rules make to the work's form and rule subjects.
async fn rule_changes(
    conn: &mut SqliteConnection,
    config: &Config,
    id: WorkId,
    work: &Work,
) -> Result<Vec<Change>, RetitleError> {
    let classifications = editions::classifications_of_work(&mut *conn, id).await?;
    let facts = EditionFacts {
        pages: editions::pages_of_work(&mut *conn, id).await?,
    };
    let target = format!("work {}", id.0);
    let mut changes = Vec::new();
    let stored_rules: Vec<String> = subjects::of_work(&mut *conn, id)
        .await?
        .into_iter()
        .filter(|subject| subject.source == AssignmentSource::Rule)
        .map(|subject| subject.key)
        .collect();
    let assigned: Vec<String> = config
        .genres
        .assign(&classifications)
        .into_iter()
        .map(|subject| subject.key.to_owned())
        .collect();
    push(
        &mut changes,
        &target,
        "rule subjects",
        list(&stored_rules).as_ref(),
        list(&assigned).as_ref(),
    );
    let manual = work
        .form
        .as_ref()
        .is_some_and(|form| form.source == AssignmentSource::Manual);
    if !manual {
        let chosen = config
            .forms
            .choose(work.work_type, &classifications, facts)
            .map(|chosen| Form {
                key: chosen.key.to_owned(),
                source: AssignmentSource::Rule,
                evidence: chosen.evidence,
            });
        push(
            &mut changes,
            &target,
            "form",
            work.form.as_ref().map(describe_form).as_ref(),
            chosen.as_ref().map(describe_form).as_ref(),
        );
    }
    Ok(changes)
}

/// The renames of the work's files whose standard names change.
async fn renames(
    conn: &mut SqliteConnection,
    config: &Config,
    work: &Work,
    editions: &[(EditionId, Edition)],
) -> Result<Vec<Rename>, RetitleError> {
    let ids: Vec<EditionId> = editions.iter().map(|(id, _)| *id).collect();
    let stored = items::of_editions(&mut *conn, &ids).await?;
    let people: HashMap<_, Agent> = agents::named(&mut *conn, &work.contributions).await?;
    let creator = work
        .contributions
        .iter()
        .find(|contribution| contribution.role == Role::Author)
        .and_then(|contribution| people.get(&contribution.agent))
        .map(|agent| agent.sort_name.clone());
    let parts = editions::parts_of(&mut *conn, &ids).await?;
    let mut renames = Vec::new();
    for item in stored {
        let Some(file) = item.file else {
            continue;
        };
        let Some((_, edition)) = editions.iter().find(|(id, _)| *id == item.item.edition) else {
            continue;
        };
        let volume = item.item.part.and_then(|part| {
            parts
                .values()
                .flatten()
                .find(|(id, _)| *id == part)
                .and_then(|(_, part)| naming::volume_number(&part.designation))
        });
        let extension = if file.format == audiobook::NAME {
            String::new()
        } else {
            Path::new(&file.path)
                .extension()
                .map_or_else(String::new, |extension| {
                    extension.to_string_lossy().into_owned()
                })
        };
        let to = naming::item_file_name(
            work,
            edition,
            creator.as_deref(),
            (volume, &item.id),
            &extension,
            config.naming,
        );
        if to != file.path {
            renames.push(Rename {
                item: item.id,
                file,
                to,
            });
        }
    }
    Ok(renames)
}

/// Renames each file to its new name, and returns the renames done; a taken name or a failure
/// restores the names already changed.
fn rename_files<'a>(root: &Path, renames: &'a [Rename]) -> Result<Vec<&'a Rename>, RetitleError> {
    let mut done = Vec::new();
    for rename in renames {
        let from = root.join(&rename.file.path);
        let to = root.join(&rename.to);
        let result = if to.exists() {
            Err(RetitleError::Exists {
                item: rename.item.0.clone(),
                path: to,
            })
        } else {
            fs::rename(&from, &to).map_err(|source| RetitleError::Rename { from, to, source })
        };
        if let Err(error) = result {
            restore(root, &done);
            return Err(error);
        }
        done.push(rename);
    }
    Ok(done)
}

fn restore(root: &Path, renamed: &[&Rename]) {
    for rename in renamed.iter().rev() {
        let (from, to) = (root.join(&rename.to), root.join(&rename.file.path));
        if let Err(error) = fs::rename(&from, &to) {
            tracing::warn!(from = %from.display(), to = %to.display(), %error, "a renamed file keeps its new name");
        }
    }
}

fn push(
    changes: &mut Vec<Change>,
    target: &str,
    field: &'static str,
    before: Option<&String>,
    after: Option<&String>,
) {
    if before != after {
        let text = |value: Option<&String>| {
            value.map_or_else(|| "none".to_owned(), |value| format!("{value:?}"))
        };
        changes.push(Change {
            target: target.to_owned(),
            field,
            before: text(before),
            after: text(after),
        });
    }
}

fn list(keys: &[String]) -> Option<String> {
    (!keys.is_empty()).then(|| keys.join(", "))
}

fn describe_form(form: &Form) -> String {
    match &form.evidence {
        Some(evidence) => format!(
            "{} (from {:?} {})",
            form.key, evidence.scheme, evidence.value
        ),
        None if form.source == AssignmentSource::Rule => format!("{} (unverified)", form.key),
        None => form.key.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::test_config;
    use crate::core::model::contribution::Contribution;
    use crate::core::model::edition::{Classification, ClassificationScheme};
    use crate::core::model::item::{Item, ItemKind};
    use crate::core::model::work::WorkType;
    use crate::store::memory;

    struct Seeded {
        pool: SqlitePool,
        config: Config,
        root: tempfile::TempDir,
        spengler: WorkId,
        hoppe: WorkId,
        item: ItemId,
    }

    async fn seeded() -> Seeded {
        let pool = memory().await;
        let root = tempfile::tempdir().unwrap();
        let mut config = test_config();
        config.archive.root = root.path().to_owned();
        subjects::sync(&pool, &config.genres).await.unwrap();
        let mut conn = pool.acquire().await.unwrap();
        let (spengler, item) = spengler(&mut conn, &config, root.path()).await;
        let hoppe = hoppe(&mut conn, &config).await;
        drop(conn);
        Seeded {
            pool,
            config,
            root,
            spengler,
            hoppe,
            item,
        }
    }

    /// The Decline of the West under its German uniform title, with an English edition and a PDF
    /// under the name of that title.
    async fn spengler(
        conn: &mut SqliteConnection,
        config: &Config,
        root: &Path,
    ) -> (WorkId, ItemId) {
        let author = agents::create(
            &mut *conn,
            &Agent {
                authorized_name: "Spengler, Oswald, 1880-1936".into(),
                display_name: "Oswald Spengler".into(),
                sort_name: "Spengler, Oswald".into(),
                ..Agent::default()
            },
        )
        .await
        .unwrap();
        let work = Work {
            original_language: Some("ger".into()),
            contributions: vec![Contribution {
                agent: author,
                role: Role::Author,
            }],
            ..Work::new("Untergang des Abendlandes", WorkType::Monograph)
        };
        let spengler = works::create(&mut *conn, &config.fields, &work)
            .await
            .unwrap();
        let edition = Edition {
            language: Some("eng".into()),
            year: Some(1991),
            non_filing: 4,
            classifications: vec![Classification {
                scheme: ClassificationScheme::Lcsh,
                value: "Civilization--History".into(),
                source: Some("loc".into()),
            }],
            ..Edition::new(spengler, "The decline of the West")
        };
        let edition = editions::create(&mut *conn, &config.fields, &edition)
            .await
            .unwrap();
        let item = file_item(conn, config, root, edition).await;
        (spengler, item)
    }

    /// A PDF item of the edition, under the name of the work's uniform title.
    async fn file_item(
        conn: &mut SqliteConnection,
        config: &Config,
        root: &Path,
        edition: EditionId,
    ) -> ItemId {
        let item = Item {
            edition,
            part: None,
            kind: ItemKind::File,
            fields: serde_json::Map::new(),
            notes: None,
        };
        let item = items::create(&mut *conn, &config.fields, &item)
            .await
            .unwrap();
        let old = format!(
            "Spengler, Oswald - Untergang des Abendlandes (1991) [{}].pdf",
            item.0
        );
        fs::write(root.join(&old), b"%PDF").unwrap();
        let file = ItemFile {
            path: old,
            format: "pdf".into(),
            byte_size: 4,
            sha256: "0".repeat(64),
            partial_md5: Some("0".repeat(32)),
            audio: None,
        };
        items::set_file(&mut *conn, &item, &file).await.unwrap();
        item
    }

    /// Democracy--The God That Failed under the title that Open Library's work gives it, with the
    /// LC transcription of its edition.
    async fn hoppe(conn: &mut SqliteConnection, config: &Config) -> WorkId {
        let work = Work::new("Democracy", WorkType::Monograph);
        let hoppe = works::create(&mut *conn, &config.fields, &work)
            .await
            .unwrap();
        let edition = Edition {
            language: Some("eng".into()),
            subtitle: Some(
                "the economics and politics of monarchy, democracy and natural order".into(),
            ),
            ..Edition::new(hoppe, "Democracy--the god that failed :")
        };
        editions::create(&mut *conn, &config.fields, &edition)
            .await
            .unwrap();
        hoppe
    }

    fn fields(plan: &Plan) -> Vec<(&str, &str, &str)> {
        plan.changes
            .iter()
            .map(|change| (change.field, change.before.as_str(), change.after.as_str()))
            .collect()
    }

    #[tokio::test]
    async fn plans_list_the_changes_and_apply_renames_the_files() {
        let seeded = seeded().await;
        let plans = plan_all(&seeded.pool, &seeded.config).await.unwrap();
        let spengler = plans
            .iter()
            .find(|plan| plan.work == seeded.spengler)
            .unwrap();
        let hoppe = plans.iter().find(|plan| plan.work == seeded.hoppe).unwrap();
        let old = format!(
            "Spengler, Oswald - Untergang des Abendlandes (1991) [{}].pdf",
            seeded.item.0
        );
        let new = format!(
            "Spengler, Oswald - The Decline of the West (1991) [{}].pdf",
            seeded.item.0
        );
        let (quoted_old, quoted_new) = (format!("{old:?}"), format!("{new:?}"));
        assert_eq!(
            fields(spengler),
            [
                (
                    "preferred title",
                    "\"Untergang des Abendlandes\"",
                    "\"The Decline of the West\""
                ),
                ("original title", "none", "\"Untergang des Abendlandes\""),
                (
                    "title proper",
                    "\"The decline of the West\"",
                    "\"The Decline of the West\""
                ),
                ("translation", "no", "yes"),
                ("rule subjects", "none", "\"philosophy/history-culture\""),
                ("form", "none", "\"nonfiction (unverified)\""),
                ("file", quoted_old.as_str(), quoted_new.as_str()),
            ]
        );
        assert_eq!(
            fields(hoppe)[..2],
            [
                (
                    "preferred title",
                    "\"Democracy\"",
                    "\"Democracy\u{2014}The God That Failed\""
                ),
                (
                    "original title",
                    "none",
                    "\"Democracy\u{2014}The God That Failed\""
                ),
            ]
        );
        assert!(seeded.root.path().join(&old).exists());

        for plan in &plans {
            apply(&seeded.pool, &seeded.config, plan).await.unwrap();
        }
        let mut conn = seeded.pool.acquire().await.unwrap();
        let stored = items::get(&mut conn, &seeded.item).await.unwrap().unwrap();
        let work = works::get(&mut conn, seeded.spengler)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (
                work.preferred_title.as_str(),
                work.original_title.as_deref(),
                seeded.root.path().join(stored.file.unwrap().path).exists(),
                seeded.root.path().join(&old).exists(),
            ),
            (
                "The Decline of the West",
                Some("Untergang des Abendlandes"),
                true,
                false
            )
        );
        drop(conn);
        assert_eq!(plan_all(&seeded.pool, &seeded.config).await.unwrap(), []);
    }

    #[tokio::test]
    async fn an_audiobook_folder_is_renamed_without_an_extension() {
        let seeded = seeded().await;
        let mut conn = seeded.pool.acquire().await.unwrap();
        let edition = items::get(&mut conn, &seeded.item)
            .await
            .unwrap()
            .unwrap()
            .item
            .edition;
        let item = Item {
            edition,
            part: None,
            kind: ItemKind::File,
            fields: serde_json::Map::new(),
            notes: None,
        };
        let item = items::create(&mut conn, &seeded.config.fields, &item)
            .await
            .unwrap();
        let old = format!(
            "Spengler, Oswald - Untergang des Abendlandes, Vol. 1 (1991) [{}]",
            item.0
        );
        fs::create_dir_all(seeded.root.path().join(&old).join("CD1")).unwrap();
        fs::write(seeded.root.path().join(&old).join("CD1/01.mp3"), b"mp3").unwrap();
        let file = ItemFile {
            path: old.clone(),
            format: audiobook::NAME.into(),
            byte_size: 3,
            sha256: "0".repeat(64),
            partial_md5: None,
            audio: None,
        };
        items::set_file(&mut *conn, &item, &file).await.unwrap();
        drop(conn);
        for plan in plan_all(&seeded.pool, &seeded.config).await.unwrap() {
            apply(&seeded.pool, &seeded.config, &plan).await.unwrap();
        }
        let mut conn = seeded.pool.acquire().await.unwrap();
        let stored = items::get(&mut conn, &item).await.unwrap().unwrap();
        let new = format!(
            "Spengler, Oswald - The Decline of the West (1991) [{}]",
            item.0
        );
        let path = stored.file.unwrap().path;
        assert_eq!(
            (
                path.as_str(),
                fs::read(seeded.root.path().join(&new).join("CD1/01.mp3")).unwrap(),
                seeded.root.path().join(&old).exists(),
            ),
            (new.as_str(), b"mp3".to_vec(), false)
        );
    }

    #[tokio::test]
    async fn a_taken_name_leaves_the_rows_and_the_files_unchanged() {
        let seeded = seeded().await;
        let plans = plan_all(&seeded.pool, &seeded.config).await.unwrap();
        let plan = plans
            .iter()
            .find(|plan| plan.work == seeded.spengler)
            .unwrap();
        let taken = seeded.root.path().join(&plan.renames[0].to);
        fs::write(&taken, b"other").unwrap();
        assert!(matches!(
            apply(&seeded.pool, &seeded.config, plan).await,
            Err(RetitleError::Exists { .. })
        ));
        let mut conn = seeded.pool.acquire().await.unwrap();
        let work = works::get(&mut conn, seeded.spengler)
            .await
            .unwrap()
            .unwrap();
        let stored = items::get(&mut conn, &seeded.item).await.unwrap().unwrap();
        assert_eq!(
            (
                work.preferred_title.as_str(),
                seeded.root.path().join(stored.file.unwrap().path).exists(),
                fs::read(&taken).unwrap(),
            ),
            ("Untergang des Abendlandes", true, b"other".to_vec())
        );
    }
}
