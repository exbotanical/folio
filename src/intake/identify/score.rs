//! The score of a candidate against the metadata embedded in the file: each component is
//! between 0 and 1, and the total is their weighted sum.

use std::collections::HashSet;

use super::{Candidate, NameKey};
use crate::core::model::edition::IdentifierScheme;
use crate::formats::Metadata;
use crate::sources::year;

const IDENTIFIER_WEIGHT: f64 = 0.4;
const TITLE_WEIGHT: f64 = 0.3;
const CREATORS_WEIGHT: f64 = 0.2;
const YEAR_WEIGHT: f64 = 0.1;

/// The articles that title comparison drops from the start of a title.
const LEADING_ARTICLES: [&str; 3] = ["the", "a", "an"];

/// How well a candidate matches a file. A component without a value on either side is 0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Score {
    pub total: f64,
    /// 1 when an ISBN of the file is an ISBN of the candidate's edition.
    pub identifier: f64,
    /// The Dice coefficient of the title words, the best over the edition title, the title with
    /// its subtitle, and the work's preferred title.
    pub title: f64,
    /// The share of the file's creators whose surnames the candidate names.
    pub creators: f64,
    /// 1 for the same year, 0.5 for years one apart.
    pub year: f64,
}

/// Scores `candidate` against the file's embedded metadata and its ISBN candidates.
#[must_use]
pub fn score(candidate: &Candidate, embedded: &Metadata, isbns: &[String]) -> Score {
    let identifier = identifier_score(candidate, isbns);
    let title = title_score(candidate, embedded);
    let creators = creators_score(candidate, embedded);
    let year = year_score(candidate, embedded);
    Score {
        total: IDENTIFIER_WEIGHT * identifier
            + TITLE_WEIGHT * title
            + CREATORS_WEIGHT * creators
            + YEAR_WEIGHT * year,
        identifier,
        title,
        creators,
        year,
    }
}

/// The candidates with their scores, the highest first; equal scores keep their order.
#[must_use]
pub fn rank(
    candidates: Vec<Candidate>,
    embedded: &Metadata,
    isbns: &[String],
) -> Vec<(Candidate, Score)> {
    let mut scored: Vec<(Candidate, Score)> = candidates
        .into_iter()
        .map(|candidate| {
            let score = score(&candidate, embedded, isbns);
            (candidate, score)
        })
        .collect();
    scored.sort_by(|a, b| b.1.total.total_cmp(&a.1.total));
    scored
}

fn identifier_score(candidate: &Candidate, isbns: &[String]) -> f64 {
    let matched = candidate.edition.identifiers.iter().any(|identifier| {
        matches!(
            identifier.scheme,
            IdentifierScheme::Isbn13 | IdentifierScheme::Isbn10
        ) && isbns.contains(&identifier.value)
    });
    if matched { 1.0 } else { 0.0 }
}

fn title_score(candidate: &Candidate, embedded: &Metadata) -> f64 {
    let Some(title) = &embedded.title else {
        return 0.0;
    };
    let full = |title: &str, subtitle: &Option<String>| match subtitle {
        Some(subtitle) => format!("{title} {subtitle}"),
        None => title.to_owned(),
    };
    let embedded_full = full(title, &embedded.subtitle);
    let edition = candidate.edition.title.as_deref();
    let pairs = [
        (Some(title.as_str()), edition.map(str::to_owned)),
        (
            Some(embedded_full.as_str()),
            edition.map(|edition| full(edition, &candidate.edition.subtitle)),
        ),
        (Some(title.as_str()), candidate.work.title.clone()),
        (Some(title.as_str()), candidate.work.original_title.clone()),
    ];
    pairs
        .iter()
        .filter_map(|(file, source)| Some(dice(&words(file.as_ref()?), &words(source.as_ref()?))))
        .fold(0.0, f64::max)
}

fn creators_score(candidate: &Candidate, embedded: &Metadata) -> f64 {
    let surnames = |names: Vec<&str>| -> HashSet<String> {
        names
            .into_iter()
            .filter_map(NameKey::parse)
            .map(|key| key.surname)
            .collect()
    };
    let file = surnames(
        embedded
            .creators
            .iter()
            .map(|creator| creator.name.as_str())
            .collect(),
    );
    if file.is_empty() {
        return 0.0;
    }
    let named = surnames(
        candidate
            .work
            .creators
            .iter()
            .chain(&candidate.edition.contributors)
            .map(|person| person.name.as_str())
            .collect(),
    );
    ratio(file.intersection(&named).count(), file.len())
}

fn year_score(candidate: &Candidate, embedded: &Metadata) -> f64 {
    let file = embedded.date.as_deref().and_then(year);
    match (file, candidate.edition.year) {
        (Some(file), Some(edition)) if file == edition => 1.0,
        (Some(file), Some(edition)) if (file - edition).abs() == 1 => 0.5,
        _ => 0.0,
    }
}

/// The lowercase ASCII words of a title without a leading English article.
fn words(title: &str) -> Vec<String> {
    let mut words: Vec<String> = deunicode::deunicode(title)
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect();
    if words.len() > 1 && LEADING_ARTICLES.contains(&words[0].as_str()) {
        words.remove(0);
    }
    words
}

/// The Dice coefficient of two sets of words: twice the shared count over the total count.
fn dice(a: &[String], b: &[String]) -> f64 {
    let a: HashSet<&String> = a.iter().collect();
    let b: HashSet<&String> = b.iter().collect();
    ratio(2 * a.intersection(&b).count(), a.len() + b.len())
}

fn ratio(numerator: usize, denominator: usize) -> f64 {
    if denominator == 0 {
        return 0.0;
    }
    let (numerator, denominator) = (
        u32::try_from(numerator).unwrap_or(u32::MAX),
        u32::try_from(denominator).unwrap_or(u32::MAX),
    );
    f64::from(numerator) / f64::from(denominator)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::edition::Identifier;
    use crate::core::model::role::Role;
    use crate::formats::Creator;
    use crate::sources::Contributor;

    fn candidate(
        title: &str,
        authors: &[&str],
        year: Option<i32>,
        isbn: Option<&str>,
    ) -> Candidate {
        let mut candidate = Candidate::default();
        candidate.edition.title = Some(title.into());
        candidate.edition.year = year;
        candidate.work.creators = authors
            .iter()
            .map(|name| Contributor::new(name, Some(Role::Author)))
            .collect();
        candidate.edition.identifiers = isbn
            .map(|value| Identifier {
                scheme: IdentifierScheme::Isbn13,
                value: value.into(),
            })
            .into_iter()
            .collect();
        candidate
    }

    fn embedded() -> Metadata {
        Metadata {
            title: Some("The Decline of the West".into()),
            subtitle: Some("An Abridged Edition".into()),
            creators: vec![Creator {
                name: "Oswald Spengler".into(),
                role: Some(Role::Author),
                file_as: None,
            }],
            date: Some("1991-01-01".into()),
            ..Metadata::default()
        }
    }

    #[test]
    fn components_score_each_kind_of_agreement() {
        let isbns = ["9780195066340".to_owned()];
        let cases = [
            (
                candidate(
                    "The decline of the West",
                    &["Spengler, Oswald"],
                    Some(1991),
                    Some("9780195066340"),
                ),
                (1.0, 1.0, 1.0, 1.0),
            ),
            (
                candidate(
                    "Decline of the West",
                    &["Oswald Spengler"],
                    Some(1990),
                    None,
                ),
                (0.0, 1.0, 1.0, 0.5),
            ),
            (
                candidate(
                    "The Decline of the West: Perspectives of World History",
                    &["Atkinson, C. F."],
                    Some(1926),
                    None,
                ),
                (0.0, 8.0 / 11.0, 0.0, 0.0),
            ),
        ];
        for (candidate, (identifier, title, creators, year)) in cases {
            let score = score(&candidate, &embedded(), &isbns);
            assert_eq!(
                (score.identifier, score.title, score.creators, score.year),
                (identifier, title, creators, year),
                "{:?}",
                candidate.edition.title
            );
        }
    }

    #[test]
    fn the_work_title_and_the_subtitle_count_toward_the_title() {
        let mut work_titled = Candidate::default();
        work_titled.work.title = Some("Decline of the West".into());
        let mut subtitled = candidate("The decline of the West", &[], None, None);
        subtitled.edition.subtitle = Some("an abridged edition".into());
        assert_eq!(
            (
                score(&work_titled, &embedded(), &[]).title,
                score(&subtitled, &embedded(), &[]).title,
            ),
            (1.0, 1.0)
        );
    }

    #[test]
    fn missing_values_score_zero() {
        let score = score(&Candidate::default(), &Metadata::default(), &[]);
        assert_eq!(
            (
                score.total,
                score.identifier,
                score.title,
                score.creators,
                score.year
            ),
            (0.0, 0.0, 0.0, 0.0, 0.0)
        );
    }

    #[test]
    fn rank_orders_candidates_by_total() {
        let isbns = ["9780195066340".to_owned()];
        let candidates = vec![
            candidate("Today and destiny", &["Oswald Spengler"], Some(1940), None),
            candidate(
                "The decline of the West",
                &["Oswald Spengler"],
                Some(1926),
                None,
            ),
            candidate(
                "The decline of the West",
                &["Oswald Spengler"],
                Some(1991),
                Some("9780195066340"),
            ),
            candidate("Unrelated", &[], None, None),
        ];
        let ranked: Vec<Option<i32>> = rank(candidates, &embedded(), &isbns)
            .into_iter()
            .map(|(candidate, _)| candidate.edition.year)
            .collect();
        assert_eq!(ranked, [Some(1991), Some(1926), Some(1940), None]);
    }
}
