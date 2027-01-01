use std::io::Write;

use sqlx::SqlitePool;

use super::Context;
use super::error::Error;
use crate::core::config::Config;
use crate::core::model::subject::AssignmentSource;
use crate::core::model::work::{Form, WorkId};
use crate::store::{self, editions, subjects, works};

/// The changes that re-evaluating the genre rules made.
#[derive(Debug, Default, PartialEq, Eq)]
struct Applied {
    works: usize,
    subjects: usize,
    forms_changed: usize,
}

/// Stores the configured subject tree and re-evaluates the genre rules for every work from its
/// stored classifications. Manual subjects and manual forms are kept.
///
/// # Errors
///
/// Returns [`Error::Config`] when the configuration does not load, [`Error::Store`] when the
/// database is missing or a write fails, and [`Error::Stdout`] when writing fails.
pub async fn apply(context: &Context, out: &mut impl Write) -> Result<(), Error> {
    let config = context.config()?;
    let pool = store::open(&config.archive.database, false).await?;
    let applied = apply_all(&pool, &config).await?;
    pool.close().await;
    writeln!(
        out,
        "{} works: {} rule subjects, {} forms changed",
        applied.works, applied.subjects, applied.forms_changed
    )
    .map_err(Error::Stdout)
}

async fn apply_all(pool: &SqlitePool, config: &Config) -> Result<Applied, Error> {
    subjects::sync(pool, &config.genres).await?;
    let mut applied = Applied::default();
    for id in works::ids(pool).await? {
        let (subjects, form_changed) = apply_to_work(pool, config, id).await?;
        applied.works += 1;
        applied.subjects += subjects;
        applied.forms_changed += usize::from(form_changed);
    }
    Ok(applied)
}

/// Returns the count of rule subjects and whether the form changed.
async fn apply_to_work(
    pool: &SqlitePool,
    config: &Config,
    id: WorkId,
) -> Result<(usize, bool), Error> {
    let classifications = editions::classifications_of_work(pool, id).await?;
    let keys = config.genres.assign(&classifications);
    subjects::replace_rule_assignments(pool, id, &keys).await?;
    let Some(work) = works::get(pool, id).await? else {
        return Ok((keys.len(), false));
    };
    if work
        .form
        .as_ref()
        .is_some_and(|form| form.source == AssignmentSource::Manual)
    {
        return Ok((keys.len(), false));
    }
    let form = config
        .forms
        .choose(work.work_type, &classifications)
        .map(|key| Form {
            key: key.to_owned(),
            source: AssignmentSource::Rule,
        });
    if form == work.form {
        return Ok((keys.len(), false));
    }
    works::set_form(pool, id, form.as_ref()).await?;
    Ok((keys.len(), true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::test_config;
    use crate::core::model::edition::{Classification, ClassificationScheme, Edition};
    use crate::core::model::subject::WorkSubject;
    use crate::core::model::work::{Work, WorkType};
    use crate::store::memory;

    async fn work(
        pool: &SqlitePool,
        config: &Config,
        work: Work,
        classifications: &[(ClassificationScheme, &str)],
    ) -> WorkId {
        let id = works::create(pool, &config.fields, &work).await.unwrap();
        let edition = Edition {
            classifications: classifications
                .iter()
                .map(|(scheme, value)| Classification {
                    scheme: *scheme,
                    value: (*value).into(),
                    source: None,
                })
                .collect(),
            ..Edition::new(id, &work.preferred_title)
        };
        editions::create(pool, &config.fields, &edition)
            .await
            .unwrap();
        id
    }

    fn form(key: &str, source: AssignmentSource) -> Form {
        Form {
            key: key.into(),
            source,
        }
    }

    #[tokio::test]
    async fn apply_sorts_works_by_their_stored_classifications() {
        let pool = memory().await;
        let config = test_config();
        let spengler = work(
            &pool,
            &config,
            Work::new("Untergang des Abendlandes", WorkType::Monograph),
            &[
                (ClassificationScheme::Lcc, "CB83 .S63"),
                (ClassificationScheme::Lcsh, "Civilization--History"),
            ],
        )
        .await;
        let zine = work(
            &pool,
            &config,
            Work {
                form: Some(form("pamphlet", AssignmentSource::Manual)),
                ..Work::new("Non-western anarchisms", WorkType::Serial)
            },
            &[
                (ClassificationScheme::Lcc, "HX828 .A33 2002z"),
                (ClassificationScheme::Lcgft, "Zines"),
            ],
        )
        .await;
        let article = work(
            &pool,
            &config,
            Work::new("On nothing", WorkType::Article),
            &[],
        )
        .await;
        subjects::sync(&pool, &config.genres).await.unwrap();
        subjects::assign(&pool, article, "philosophy")
            .await
            .unwrap();

        let applied = apply_all(&pool, &config).await.unwrap();
        let outcome = |id| {
            let pool = pool.clone();
            async move {
                let keys: Vec<String> = subjects::of_work(&pool, id)
                    .await
                    .unwrap()
                    .into_iter()
                    .map(|WorkSubject { key, .. }| key)
                    .collect();
                (keys, works::get(&pool, id).await.unwrap().unwrap().form)
            }
        };
        assert_eq!(
            applied,
            Applied {
                works: 3,
                subjects: 4,
                forms_changed: 1
            }
        );
        assert_eq!(
            outcome(spengler).await,
            (
                vec![
                    "philosophy/history-culture".into(),
                    "history".into(),
                    "history/civilizations".into()
                ],
                Some(form("treatise", AssignmentSource::Rule))
            )
        );
        assert_eq!(
            outcome(zine).await,
            (
                vec!["political-theory/socialism-anarchism".into()],
                Some(form("pamphlet", AssignmentSource::Manual))
            )
        );
        assert_eq!(outcome(article).await, (vec!["philosophy".into()], None));
        assert_eq!(
            apply_all(&pool, &config).await.unwrap(),
            Applied {
                works: 3,
                subjects: 4,
                forms_changed: 0
            }
        );
    }
}
