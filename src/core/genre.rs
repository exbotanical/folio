//! Genre rules. Subject nodes match LCSH headings, Wikidata main subjects, and LCC ranges, in
//! that order of precedence; a work's form comes from its first mapped LCGFT term, then an LCSH
//! form subdivision, then a Wikidata genre that the edition makes plausible, and otherwise the
//! fallback form for monographs, which is unverified. Each rule assignment keeps the
//! classification that chose it.

use std::collections::HashSet;
use std::fmt;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::core::model::edition::{Classification, ClassificationScheme};
use crate::core::model::work::WorkType;

/// Class numbers are compared as integers scaled by 10^4, which keeps four decimal places.
const CLASS_NUMBER_SCALE: u64 = 10_000;
const MAX_CLASS_LETTERS: usize = 3;
/// The most subjects that the rules assign to one work.
pub const MAX_RULE_SUBJECTS: usize = 2;

/// The `[genres]` table of the configuration file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct GenresEntry {
    pub subjects: Vec<SubjectEntry>,
}

/// A `[[genres.subjects]]` entry. The key is a path of segments separated by `/`, and the
/// parent of a key is the entry before it in the list whose key is the path without its last
/// segment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SubjectEntry {
    pub key: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lcc: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lcsh: Vec<String>,
    /// The labels of Wikidata main subjects (P921).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wikidata: Vec<String>,
}

/// The `[forms]` table of the configuration file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct FormsEntry {
    /// The form of a monograph that no mapping matches.
    pub monograph_fallback: String,
    pub vocabulary: Vec<FormEntry>,
}

/// A `[[forms.vocabulary]]` entry with the terms that map to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct FormEntry {
    pub key: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lcgft: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lcsh_subdivisions: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wikidata: Vec<String>,
    /// The LCC classes, such as `P`, within which a Wikidata genre maps to this form; a work
    /// without an LCC number passes, and an empty list passes every work.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wikidata_lcc: Vec<String>,
    /// The most pages an edition can have for a Wikidata genre to map to this form; the page
    /// count must be known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wikidata_max_pages: Option<u32>,
    /// The fewest pages an edition can have for a Wikidata genre to map to this form; the page
    /// count must be known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wikidata_min_pages: Option<u32>,
}

/// A `[genres]` or `[forms]` entry that does not define a rule.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum GenreError {
    #[error("the key {key:?} is not lowercase letters and digits in hyphenated segments")]
    InvalidKey { key: String },

    #[error("two entries have the key {key}")]
    DuplicateKey { key: String },

    #[error("the parent of {key} is not an earlier subject")]
    MissingParent { key: String },

    #[error("{range:?} of {key} is not an LCC range such as BD, B-BJ, CB3-482, or D204-")]
    InvalidLccRange { key: String, range: String },

    #[error("{key} has an empty LCSH heading")]
    EmptyHeading { key: String },

    #[error("the monograph fallback {key} is not a form of the vocabulary")]
    UnknownFallback { key: String },
}

/// An LCC class number such as `482` or `970.9`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ClassNumber(u64);

impl ClassNumber {
    /// Parses digits with an optional decimal part, returning the number and the rest of the
    /// text. A period not followed by a digit, as in `3.D742`, starts the rest.
    fn parse_prefix(text: &str) -> Option<(Self, &str)> {
        let integer_end = text
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(text.len());
        let integer: u64 = text[..integer_end].parse().ok()?;
        let mut value = integer.checked_mul(CLASS_NUMBER_SCALE)?;
        let mut rest = &text[integer_end..];
        if let Some(fraction) = rest.strip_prefix('.')
            && fraction.starts_with(|c: char| c.is_ascii_digit())
        {
            let end = fraction
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(fraction.len());
            let mut scale = CLASS_NUMBER_SCALE;
            for digit in fraction[..end].bytes().take(4) {
                scale /= 10;
                value += u64::from(digit - b'0') * scale;
            }
            rest = &fraction[end..];
        }
        Some((Self(value), rest))
    }
}

impl fmt::Display for ClassNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (integer, fraction) = (self.0 / CLASS_NUMBER_SCALE, self.0 % CLASS_NUMBER_SCALE);
        if fraction == 0 {
            write!(f, "{integer}")
        } else {
            let digits = format!("{fraction:04}");
            write!(f, "{integer}.{}", digits.trim_end_matches('0'))
        }
    }
}

/// The class letters and class number at the start of an LCC call number, such as `CB` and
/// `83` of `CB83 .S63`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallNumber {
    letters: String,
    number: Option<ClassNumber>,
}

impl CallNumber {
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let (letters, rest) = split_letters(text)?;
        let rest = rest.trim_start();
        let number = ClassNumber::parse_prefix(rest).map(|(number, _)| number);
        Some(Self { letters, number })
    }
}

/// A seed rule's LCC range. A range of class letters includes every class that starts with its
/// last letters, so `D-F` includes `FC`; a range of numbers applies within one class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LccRange {
    Letters {
        from: String,
        to: String,
    },
    Numbers {
        letters: String,
        from: ClassNumber,
        to: Option<ClassNumber>,
    },
}

impl LccRange {
    /// Parses `BD`, `B-BJ`, `CB3-482`, or the open range `D204-`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (letters, rest) = split_letters(text)?;
        if rest.is_empty() {
            return Some(Self::Letters {
                from: letters.clone(),
                to: letters,
            });
        }
        if let Some(to) = rest.strip_prefix('-') {
            let (to, tail) = split_letters(to)?;
            return (tail.is_empty() && letters <= to)
                .then_some(Self::Letters { from: letters, to });
        }
        let (from, rest) = ClassNumber::parse_prefix(rest)?;
        let rest = rest.strip_prefix('-')?;
        let to = if rest.is_empty() {
            None
        } else {
            match ClassNumber::parse_prefix(rest)? {
                (to, "") if from <= to => Some(to),
                _ => return None,
            }
        };
        Some(Self::Numbers { letters, from, to })
    }

    #[must_use]
    pub fn contains(&self, call: &CallNumber) -> bool {
        match self {
            Self::Letters { from, to } => {
                call.letters >= *from
                    && (call.letters <= *to || call.letters.starts_with(to.as_str()))
            }
            Self::Numbers { letters, from, to } => {
                call.letters == *letters
                    && call
                        .number
                        .is_some_and(|number| number >= *from && to.is_none_or(|to| number <= to))
            }
        }
    }
}

impl fmt::Display for LccRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Letters { from, to } if from == to => write!(f, "{from}"),
            Self::Letters { from, to } => write!(f, "{from}-{to}"),
            Self::Numbers { letters, from, to } => {
                write!(f, "{letters}{from}-")?;
                to.map_or(Ok(()), |to| write!(f, "{to}"))
            }
        }
    }
}

/// An LCSH heading as its subdivisions, compared without case and trailing periods. A rule's
/// heading matches every heading that starts with its subdivisions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading(Vec<String>);

impl Heading {
    pub fn parse(text: &str) -> Self {
        Self(
            text.split("--")
                .map(normalize_term)
                .filter(|part| !part.is_empty())
                .collect(),
        )
    }

    #[must_use]
    pub fn starts_with(&self, prefix: &Self) -> bool {
        !prefix.0.is_empty() && self.0.starts_with(&prefix.0)
    }

    fn subdivisions(&self) -> &[String] {
        self.0.get(1..).unwrap_or_default()
    }
}

/// A subject node with the LCC ranges and LCSH headings that assign it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubjectRule {
    pub key: String,
    pub label: String,
    pub lcc: Vec<LccRange>,
    pub lcsh: Vec<String>,
    pub wikidata: Vec<String>,
}

impl SubjectRule {
    /// The key of the parent node, which is the key without its last segment.
    #[must_use]
    pub fn parent(&self) -> Option<&str> {
        self.key.rsplit_once('/').map(|(parent, _)| parent)
    }

    fn depth(&self) -> usize {
        self.key.split('/').count()
    }

    fn is_ancestor_of(&self, other: &Self) -> bool {
        other
            .key
            .strip_prefix(self.key.as_str())
            .is_some_and(|rest| rest.starts_with('/'))
    }

    /// The first LCSH heading of `classifications` that one of this node's headings starts.
    fn heading_match<'a>(
        &self,
        classifications: &'a [Classification],
    ) -> Option<&'a Classification> {
        let rules: Vec<Heading> = self.lcsh.iter().map(|rule| Heading::parse(rule)).collect();
        of_scheme(classifications, ClassificationScheme::Lcsh).find(|classification| {
            let heading = Heading::parse(&classification.value);
            rules.iter().any(|rule| heading.starts_with(rule))
        })
    }

    /// The first Wikidata main subject of `classifications` that this node names.
    fn subject_match<'a>(
        &self,
        classifications: &'a [Classification],
    ) -> Option<&'a Classification> {
        of_scheme(classifications, ClassificationScheme::WikidataSubject).find(|classification| {
            let label = normalize_term(&classification.value);
            self.wikidata
                .iter()
                .any(|rule| normalize_term(rule) == label)
        })
    }

    /// The first LCC number of `classifications` that one of this node's ranges contains.
    fn class_match<'a>(&self, classifications: &'a [Classification]) -> Option<&'a Classification> {
        of_scheme(classifications, ClassificationScheme::Lcc).find(|classification| {
            CallNumber::parse(&classification.value)
                .is_some_and(|call| self.lcc.iter().any(|range| range.contains(&call)))
        })
    }
}

/// A subject node that the rules assign, with the classification that matched it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssignedSubject<'a> {
    pub key: &'a str,
    pub evidence: Classification,
}

/// A form that the rules choose, with the classification that chose it; `None` evidence marks
/// the monograph fallback, which no classification supports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChosenForm<'a> {
    pub key: &'a str,
    pub evidence: Option<Classification>,
}

/// What the form rules read about an edition beside its classifications.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EditionFacts {
    pub pages: Option<u32>,
}

/// The configured subject tree, with each parent before its children.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Genres(Vec<SubjectRule>);

impl Genres {
    /// # Errors
    ///
    /// Returns a [`GenreError`] for the first entry that does not define a rule.
    pub fn from_entry(entry: GenresEntry) -> Result<Self, GenreError> {
        let mut keys = HashSet::new();
        let mut rules = Vec::with_capacity(entry.subjects.len());
        for subject in entry.subjects {
            let rule = subject_rule(subject)?;
            if rule.parent().is_some_and(|parent| !keys.contains(parent)) {
                return Err(GenreError::MissingParent { key: rule.key });
            }
            if !keys.insert(rule.key.clone()) {
                return Err(GenreError::DuplicateKey { key: rule.key });
            }
            rules.push(rule);
        }
        Ok(Self(rules))
    }

    #[must_use]
    pub fn to_entry(&self) -> GenresEntry {
        GenresEntry {
            subjects: self
                .0
                .iter()
                .map(|rule| SubjectEntry {
                    key: rule.key.clone(),
                    label: rule.label.clone(),
                    lcc: rule.lcc.iter().map(ToString::to_string).collect(),
                    lcsh: rule.lcsh.clone(),
                    wikidata: rule.wikidata.clone(),
                })
                .collect(),
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &SubjectRule> {
        self.0.iter()
    }

    /// The subjects that the classifications place the work under, at most
    /// [`MAX_RULE_SUBJECTS`], the most specific first. The nodes that an LCSH heading matches
    /// come first, then those that a Wikidata main subject matches; the nodes that an LCC number
    /// matches count only when neither matches any. A node whose descendant also matches is left
    /// out, and nodes of equal depth keep the order of their group and then of the tree.
    pub fn assign(&self, classifications: &[Classification]) -> Vec<AssignedSubject<'_>> {
        let matched =
            |find: for<'c> fn(&SubjectRule, &'c [Classification]) -> Option<&'c Classification>| {
                let mut found: Vec<(&SubjectRule, &Classification)> = self
                    .0
                    .iter()
                    .filter_map(|rule| Some((rule, find(rule, classifications)?)))
                    .collect();
                found.sort_by_key(|(rule, _)| std::cmp::Reverse(rule.depth()));
                found
            };
        let mut found = matched(SubjectRule::heading_match);
        found.extend(matched(SubjectRule::subject_match));
        if found.is_empty() {
            found = matched(SubjectRule::class_match);
        }
        let mut assigned: Vec<(&SubjectRule, &Classification)> = Vec::new();
        for (rule, evidence) in &found {
            let covered = assigned.iter().any(|(chosen, _)| chosen.key == rule.key)
                || found.iter().any(|(other, _)| rule.is_ancestor_of(other));
            if !covered {
                assigned.push((rule, evidence));
            }
        }
        assigned
            .into_iter()
            .take(MAX_RULE_SUBJECTS)
            .map(|(rule, evidence)| AssignedSubject {
                key: rule.key.as_str(),
                evidence: evidence.clone(),
            })
            .collect()
    }
}

/// A form of the vocabulary with the terms that map to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormRule {
    pub key: String,
    pub label: String,
    pub lcgft: Vec<String>,
    pub lcsh_subdivisions: Vec<String>,
    pub wikidata: Vec<String>,
    pub wikidata_lcc: Vec<String>,
    pub wikidata_max_pages: Option<u32>,
    pub wikidata_min_pages: Option<u32>,
}

impl FormRule {
    /// Whether the edition makes a Wikidata genre that maps to this form plausible: its LCC
    /// numbers fall in one of the form's classes, and its page count meets the form's bounds.
    fn plausible(&self, classifications: &[Classification], facts: EditionFacts) -> bool {
        let classes: Vec<CallNumber> = values(classifications, ClassificationScheme::Lcc)
            .filter_map(CallNumber::parse)
            .collect();
        let in_class = self.wikidata_lcc.is_empty()
            || classes.is_empty()
            || classes.iter().any(|call| {
                self.wikidata_lcc
                    .iter()
                    .any(|class| call.letters.starts_with(&class.to_ascii_uppercase()))
            });
        let bounded = |bound: Option<u32>, within: fn(u32, u32) -> bool| {
            bound.is_none_or(|bound| facts.pages.is_some_and(|pages| within(pages, bound)))
        };
        in_class
            && bounded(self.wikidata_max_pages, |pages, max| pages <= max)
            && bounded(self.wikidata_min_pages, |pages, min| pages >= min)
    }
}

/// The configured form vocabulary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Forms {
    pub monograph_fallback: String,
    rules: Vec<FormRule>,
}

impl Forms {
    /// # Errors
    ///
    /// Returns a [`GenreError`] for the first entry that does not define a rule.
    pub fn from_entry(entry: FormsEntry) -> Result<Self, GenreError> {
        let mut keys = HashSet::new();
        for form in &entry.vocabulary {
            if !is_segment(&form.key) {
                return Err(GenreError::InvalidKey {
                    key: form.key.clone(),
                });
            }
            if !keys.insert(form.key.as_str()) {
                return Err(GenreError::DuplicateKey {
                    key: form.key.clone(),
                });
            }
        }
        if !keys.contains(entry.monograph_fallback.as_str()) {
            return Err(GenreError::UnknownFallback {
                key: entry.monograph_fallback,
            });
        }
        let rules = entry
            .vocabulary
            .into_iter()
            .map(|form| FormRule {
                key: form.key,
                label: form.label,
                lcgft: form.lcgft,
                lcsh_subdivisions: form.lcsh_subdivisions,
                wikidata: form.wikidata,
                wikidata_lcc: form.wikidata_lcc,
                wikidata_max_pages: form.wikidata_max_pages,
                wikidata_min_pages: form.wikidata_min_pages,
            })
            .collect();
        Ok(Self {
            monograph_fallback: entry.monograph_fallback,
            rules,
        })
    }

    #[must_use]
    pub fn to_entry(&self) -> FormsEntry {
        FormsEntry {
            monograph_fallback: self.monograph_fallback.clone(),
            vocabulary: self
                .rules
                .iter()
                .map(|rule| FormEntry {
                    key: rule.key.clone(),
                    label: rule.label.clone(),
                    lcgft: rule.lcgft.clone(),
                    lcsh_subdivisions: rule.lcsh_subdivisions.clone(),
                    wikidata: rule.wikidata.clone(),
                    wikidata_lcc: rule.wikidata_lcc.clone(),
                    wikidata_max_pages: rule.wikidata_max_pages,
                    wikidata_min_pages: rule.wikidata_min_pages,
                })
                .collect(),
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &FormRule> {
        self.rules.iter()
    }

    /// The form that the classifications map to, with the classification that chose it: the
    /// first LCGFT term that maps to a form, else the first LCSH form subdivision that does,
    /// else the first Wikidata genre that maps to a form the edition makes plausible, else the
    /// monograph fallback of a monograph, without evidence.
    #[must_use]
    pub fn choose(
        &self,
        work_type: WorkType,
        classifications: &[Classification],
        facts: EditionFacts,
    ) -> Option<ChosenForm<'_>> {
        let lcgft = of_scheme(classifications, ClassificationScheme::Lcgft).find_map(|term| {
            self.find(&term.value, |rule| &rule.lcgft)
                .map(|rule| chosen(rule, term))
        });
        let subdivision = || {
            of_scheme(classifications, ClassificationScheme::Lcsh).find_map(|heading| {
                Heading::parse(&heading.value)
                    .subdivisions()
                    .iter()
                    .find_map(|part| self.find(part, |rule| &rule.lcsh_subdivisions))
                    .map(|rule| chosen(rule, heading))
            })
        };
        let wikidata = || {
            of_scheme(classifications, ClassificationScheme::WikidataGenre).find_map(|genre| {
                self.find(&genre.value, |rule| &rule.wikidata)
                    .filter(|rule| rule.plausible(classifications, facts))
                    .map(|rule| chosen(rule, genre))
            })
        };
        let fallback = || {
            (work_type == WorkType::Monograph).then_some(ChosenForm {
                key: self.monograph_fallback.as_str(),
                evidence: None,
            })
        };
        lcgft
            .or_else(subdivision)
            .or_else(wikidata)
            .or_else(fallback)
    }

    fn find(&self, term: &str, terms: impl Fn(&FormRule) -> &[String]) -> Option<&FormRule> {
        let term = normalize_term(term);
        self.rules.iter().find(|rule| {
            terms(rule)
                .iter()
                .any(|mapped| normalize_term(mapped) == term)
        })
    }
}

fn chosen<'a>(rule: &'a FormRule, classification: &Classification) -> ChosenForm<'a> {
    ChosenForm {
        key: rule.key.as_str(),
        evidence: Some(classification.clone()),
    }
}

fn subject_rule(entry: SubjectEntry) -> Result<SubjectRule, GenreError> {
    if entry.key.is_empty() || !entry.key.split('/').all(is_segment) {
        return Err(GenreError::InvalidKey { key: entry.key });
    }
    if entry
        .lcsh
        .iter()
        .any(|heading| Heading::parse(heading).0.is_empty())
    {
        return Err(GenreError::EmptyHeading { key: entry.key });
    }
    let mut lcc = Vec::with_capacity(entry.lcc.len());
    for range in &entry.lcc {
        match LccRange::parse(range) {
            Some(parsed) => lcc.push(parsed),
            None => {
                return Err(GenreError::InvalidLccRange {
                    key: entry.key,
                    range: range.clone(),
                });
            }
        }
    }
    Ok(SubjectRule {
        key: entry.key,
        label: entry.label,
        lcc,
        lcsh: entry.lcsh,
        wikidata: entry.wikidata,
    })
}

fn of_scheme(
    classifications: &[Classification],
    scheme: ClassificationScheme,
) -> impl Iterator<Item = &Classification> {
    classifications
        .iter()
        .filter(move |classification| classification.scheme == scheme)
}

fn values(
    classifications: &[Classification],
    scheme: ClassificationScheme,
) -> impl Iterator<Item = &str> {
    of_scheme(classifications, scheme).map(|classification| classification.value.as_str())
}

/// Splits one to three leading class letters, in upper case, from the rest of `text`.
fn split_letters(text: &str) -> Option<(String, &str)> {
    let end = text
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(text.len());
    (1..=MAX_CLASS_LETTERS)
        .contains(&end)
        .then(|| (text[..end].to_ascii_uppercase(), &text[end..]))
}

fn is_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

fn normalize_term(term: &str) -> String {
    term.trim().trim_end_matches('.').trim_end().to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn classification(scheme: ClassificationScheme, value: &str) -> Classification {
        Classification {
            scheme,
            value: value.into(),
            source: None,
        }
    }

    /// The keys of the subjects that `assign` returns, each with its evidence.
    type Assigned = Vec<(&'static str, Classification)>;

    fn subject(key: &str, lcc: &[&str], lcsh: &[&str]) -> SubjectEntry {
        SubjectEntry {
            key: key.into(),
            label: key.into(),
            lcc: lcc.iter().map(ToString::to_string).collect(),
            lcsh: lcsh.iter().map(ToString::to_string).collect(),
            wikidata: Vec::new(),
        }
    }

    fn form(key: &str, lcgft: &[&str], subdivisions: &[&str], wikidata: &[&str]) -> FormEntry {
        let strings = |terms: &[&str]| terms.iter().map(ToString::to_string).collect();
        FormEntry {
            key: key.into(),
            label: key.into(),
            lcgft: strings(lcgft),
            lcsh_subdivisions: strings(subdivisions),
            wikidata: strings(wikidata),
            wikidata_lcc: Vec::new(),
            wikidata_max_pages: None,
            wikidata_min_pages: None,
        }
    }

    #[test]
    fn lcc_ranges_contain_the_call_numbers_they_cover() {
        let cases = [
            ("B-BJ", "B2430 .N4", true),
            ("B-BJ", "BD111 .H4", true),
            ("B-BJ", "BJ1012", true),
            ("B-BJ", "BL830 .D3", false),
            ("B-BJ", "AZ101", false),
            ("D-F", "DA30", true),
            ("D-F", "E178", true),
            ("D-F", "FC161", true),
            ("D-F", "G70", false),
            ("DA-DR", "D20", false),
            ("DA-DR", "DJK4", true),
            ("P", "PZ3.D742", true),
            ("P", "PG3326 .B7 1992", true),
            ("P", "Q1", false),
            ("JA", "JC11", false),
            ("HX", "hx828 .a33 2002z", true),
            ("CB3-482", "CB83 .S63", true),
            ("CB3-482", "CB3", true),
            ("CB3-482", "CB482", true),
            ("CB3-482", "CB482.5", false),
            ("CB3-482", "CB2.9", false),
            ("CB3-482", "C83", false),
            ("CB3-482", "CB", false),
            ("HX821-970.9", "HX970.85", true),
            ("HX821-970.9", "HX970.91", false),
            ("HX821-970.9", "HX 828 .A33", true),
            ("D204-", "D204", true),
            ("D204-", "D1065.5", true),
            ("D204-", "D203.9", false),
            ("D1-24.5", "D24.5", true),
            ("PT7101-7338", "PT7234.E5 L37 2014", true),
        ];
        for (range, call, expected) in cases {
            let parsed = LccRange::parse(range).unwrap();
            let call_number = CallNumber::parse(call).unwrap();
            assert_eq!(parsed.contains(&call_number), expected, "{range} {call}");
        }
    }

    #[test]
    fn lcc_ranges_print_as_they_parse() {
        for range in [
            "B",
            "B-BJ",
            "CB3-482",
            "D204-",
            "D1-24.5",
            "HX821-970.9",
            "PG3000-3493",
        ] {
            assert_eq!(LccRange::parse(range).unwrap().to_string(), range);
        }
    }

    #[test]
    fn malformed_lcc_ranges_do_not_parse() {
        for range in [
            "", "-", "ABCD", "B-", "BJ-B", "B-BJ1", "CB3", "CB482-3", "CB3-482x", "3-4", "CB3-B4",
        ] {
            assert_eq!(LccRange::parse(range), None, "{range:?}");
        }
        assert!(LccRange::parse("CB3-").is_some());
    }

    #[test]
    fn headings_match_rules_that_start_their_subdivisions() {
        let cases = [
            ("Anarchism", "Anarchism--History--19th century", true),
            ("Anarchism", "anarchism.", true),
            ("History--Philosophy", "History--Philosophy", true),
            ("History--Philosophy", "History--Study and teaching", false),
            ("Mythology, Norse", "Mythology, Norse--Poetry", true),
            ("Civilization--History", "Civilization", false),
            ("Socialism", "Christian socialism", false),
        ];
        for (rule, heading, expected) in cases {
            assert_eq!(
                Heading::parse(heading).starts_with(&Heading::parse(rule)),
                expected,
                "{rule} {heading}"
            );
        }
    }

    #[test]
    fn assign_prefers_headings_then_main_subjects_then_classes_and_keeps_two() {
        let genres = Genres::from_entry(GenresEntry {
            subjects: vec![
                subject("history", &["C", "D-F"], &[]),
                subject("history/civilizations", &["CB", "D1-24.5"], &[]),
                subject("philosophy", &["B-BJ"], &[]),
                subject(
                    "philosophy/history-culture",
                    &["CB3-482"],
                    &["History--Philosophy", "Civilization--History"],
                ),
                SubjectEntry {
                    wikidata: vec!["Traditionalist School".into()],
                    ..subject("philosophy/tradition", &[], &["Tradition (Philosophy)"])
                },
                subject("politics", &["JA", "JC"], &["Political science"]),
                subject("politics/anarchism", &["HX"], &["Anarchism"]),
                subject("politics/libertarianism", &["HB95-95"], &["Libertarianism"]),
            ],
        })
        .unwrap();
        let lcc = |value| classification(ClassificationScheme::Lcc, value);
        let lcsh = |value| classification(ClassificationScheme::Lcsh, value);
        let subject = |value| classification(ClassificationScheme::WikidataSubject, value);
        let cases: [(Vec<Classification>, Assigned); 8] = [
            (
                vec![lcc("CB83 .S63"), lcsh("Civilization--History")],
                vec![("philosophy/history-culture", lcsh("Civilization--History"))],
            ),
            (
                vec![lcc("D16.8 .E8513 1995"), lcsh("History--Philosophy")],
                vec![("philosophy/history-culture", lcsh("History--Philosophy"))],
            ),
            (
                vec![lcc("D16.8 .E8513 1995"), subject("traditionalist school")],
                vec![("philosophy/tradition", subject("traditionalist school"))],
            ),
            (
                vec![
                    lcsh("Political science"),
                    lcsh("Anarchism"),
                    lcsh("Libertarianism"),
                    lcsh("Tradition (Philosophy)"),
                ],
                vec![
                    ("philosophy/tradition", lcsh("Tradition (Philosophy)")),
                    ("politics/anarchism", lcsh("Anarchism")),
                ],
            ),
            (
                vec![lcc("CB83 .S63")],
                vec![
                    ("history/civilizations", lcc("CB83 .S63")),
                    ("philosophy/history-culture", lcc("CB83 .S63")),
                ],
            ),
            (
                vec![lcc("HB95 .R68")],
                vec![("politics/libertarianism", lcc("HB95 .R68"))],
            ),
            (vec![lcc("not a call number"), lcsh("Cooking")], vec![]),
            (vec![], vec![]),
        ];
        for (classifications, expected) in cases {
            let assigned: Vec<(&str, Classification)> = genres
                .assign(&classifications)
                .into_iter()
                .map(|subject| (subject.key, subject.evidence))
                .collect();
            assert_eq!(assigned, expected, "{classifications:?}");
        }
    }

    #[test]
    fn invalid_subject_entries_are_errors() {
        let cases = [
            (
                vec![subject("", &[], &[])],
                GenreError::InvalidKey { key: String::new() },
            ),
            (
                vec![subject("Philosophy", &[], &[])],
                GenreError::InvalidKey {
                    key: "Philosophy".into(),
                },
            ),
            (
                vec![subject("a//b", &[], &[])],
                GenreError::InvalidKey { key: "a//b".into() },
            ),
            (
                vec![subject("a-", &[], &[])],
                GenreError::InvalidKey { key: "a-".into() },
            ),
            (
                vec![subject("a", &[], &[]), subject("a", &[], &[])],
                GenreError::DuplicateKey { key: "a".into() },
            ),
            (
                vec![subject("a/b", &[], &[]), subject("a", &[], &[])],
                GenreError::MissingParent { key: "a/b".into() },
            ),
            (
                vec![subject("a", &["B-"], &[])],
                GenreError::InvalidLccRange {
                    key: "a".into(),
                    range: "B-".into(),
                },
            ),
            (
                vec![subject("a", &[], &[" -- "])],
                GenreError::EmptyHeading { key: "a".into() },
            ),
        ];
        for (subjects, expected) in cases {
            assert_eq!(Genres::from_entry(GenresEntry { subjects }), Err(expected));
        }
    }

    /// A vocabulary whose treatise, essay, and novel check the Wikidata genres that map to them.
    fn checked_forms() -> Forms {
        Forms::from_entry(FormsEntry {
            monograph_fallback: "nonfiction".into(),
            vocabulary: vec![
                form("nonfiction", &[], &[], &[]),
                FormEntry {
                    wikidata_min_pages: Some(50),
                    ..form("treatise", &["Treatises"], &[], &["treatise"])
                },
                FormEntry {
                    wikidata_max_pages: Some(150),
                    ..form("essay", &["Essays"], &[], &["essay"])
                },
                FormEntry {
                    wikidata_lcc: vec!["P".into()],
                    ..form("novel", &["Novels", "Fiction"], &["Fiction"], &["novel"])
                },
                form("poetry", &["Poetry"], &["Poetry"], &[]),
                form("zine", &["Zines"], &[], &[]),
            ],
        })
        .unwrap()
    }

    #[test]
    fn choose_follows_the_evidence_order_and_checks_wikidata_genres() {
        let forms = checked_forms();
        let lcgft = |value| classification(ClassificationScheme::Lcgft, value);
        let lcsh = |value| classification(ClassificationScheme::Lcsh, value);
        let lcc = |value| classification(ClassificationScheme::Lcc, value);
        let wikidata = |value| classification(ClassificationScheme::WikidataGenre, value);
        let pages = |pages| EditionFacts { pages };
        let cases = [
            (
                WorkType::Monograph,
                vec![lcgft("Zines")],
                None,
                Some(("zine", Some(lcgft("Zines")))),
            ),
            (
                WorkType::Monograph,
                vec![lcgft("Festschriften"), lcgft("poetry."), lcgft("Zines")],
                None,
                Some(("poetry", Some(lcgft("poetry.")))),
            ),
            (
                WorkType::Monograph,
                vec![lcsh("Brothers--Fiction"), lcgft("Essays")],
                None,
                Some(("essay", Some(lcgft("Essays")))),
            ),
            (
                WorkType::Monograph,
                vec![lcsh("Fathers and sons--Fiction"), wikidata("essay")],
                Some(40),
                Some(("novel", Some(lcsh("Fathers and sons--Fiction")))),
            ),
            (
                WorkType::Monograph,
                vec![wikidata("essay")],
                Some(40),
                Some(("essay", Some(wikidata("essay")))),
            ),
            (
                WorkType::Monograph,
                vec![wikidata("essay")],
                Some(900),
                Some(("nonfiction", None)),
            ),
            (
                WorkType::Monograph,
                vec![wikidata("essay")],
                None,
                Some(("nonfiction", None)),
            ),
            (
                WorkType::Monograph,
                vec![wikidata("essay"), wikidata("treatise")],
                Some(400),
                Some(("treatise", Some(wikidata("treatise")))),
            ),
            (
                WorkType::Monograph,
                vec![lcc("B2430 .N4"), wikidata("novel")],
                None,
                Some(("nonfiction", None)),
            ),
            (
                WorkType::Serial,
                vec![lcc("PG3326 .B7"), wikidata("Novel")],
                None,
                Some(("novel", Some(wikidata("Novel")))),
            ),
            (
                WorkType::Monograph,
                vec![lcsh("Fiction")],
                None,
                Some(("nonfiction", None)),
            ),
            (WorkType::Article, vec![], None, None),
            (
                WorkType::Serial,
                vec![wikidata("philosophical fiction")],
                None,
                None,
            ),
        ];
        for (work_type, classifications, count, expected) in cases {
            let chosen = forms.choose(work_type, &classifications, pages(count));
            assert_eq!(
                chosen.map(|form| (form.key, form.evidence)),
                expected,
                "{classifications:?} {count:?}"
            );
        }
    }

    #[test]
    fn invalid_form_entries_are_errors() {
        let entry = |fallback: &str, keys: &[&str]| FormsEntry {
            monograph_fallback: fallback.into(),
            vocabulary: keys.iter().map(|key| form(key, &[], &[], &[])).collect(),
        };
        let cases = [
            (
                entry("essay", &["Essay"]),
                GenreError::InvalidKey {
                    key: "Essay".into(),
                },
            ),
            (
                entry("essay", &["essay", "essay"]),
                GenreError::DuplicateKey {
                    key: "essay".into(),
                },
            ),
            (
                entry("treatise", &["essay"]),
                GenreError::UnknownFallback {
                    key: "treatise".into(),
                },
            ),
        ];
        for (entry, expected) in cases {
            assert_eq!(Forms::from_entry(entry), Err(expected));
        }
    }
}
