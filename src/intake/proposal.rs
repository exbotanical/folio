//! The proposal that identification stores on an intake entry: what the file embeds, the ranked
//! candidates that the sources returned, and the draft catalogue entry that apply files.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::capture::CaptureDetails;
use super::identify::Candidate;
use super::identify::score::Score;
use crate::core::fields::FieldValues;
use crate::core::model::edition::{Classification, Identifier, Part, Series};
use crate::core::model::item::{ItemFile, ItemId, ItemKind};
use crate::core::model::role::Role;
use crate::core::model::subject::{AssignmentSource, WorkSubject};
use crate::core::model::work::{Form, WorkTitle, WorkType};
use crate::core::naming;
use crate::core::title::{self, EditionTitle, TitleSources};
use crate::formats::{Creator, Metadata, WriteBlock};
use crate::sources::{Contributor, SourceName, year};

/// What an intake entry proposes to file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Proposal {
    /// What the file of an inbox entry embeds; a capture has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<FileFacts>,
    /// The candidates that the sources returned, the highest score first.
    #[serde(default)]
    pub candidates: Vec<ScoredCandidate>,
    /// The entry that apply files: the top candidate, or the file's embedded metadata when no
    /// source returned one, as edited.
    pub draft: Draft,
    /// Why apply files the file without writing metadata into it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub write_block: Option<WriteBlock>,
    /// The lookups that failed, each as the error and its causes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lookup_errors: Vec<String>,
    /// The archived file item that the inbox file duplicates: an identical file, or a file of
    /// the same edition, part, and format.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duplicate: Option<Duplicate>,
    /// The physical copies of the draft's edition that the catalogue holds.
    #[serde(default)]
    pub copies: u32,
    /// The values that automatic intake needs and the draft lacks; an entry with any waits for
    /// review.
    #[serde(default)]
    pub missing: Vec<DraftField>,
    /// What the genre and translation rules decide for the draft as it is.
    #[serde(default)]
    pub rules: RuleResults,
}

/// A value of a draft that automatic intake needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DraftField {
    Title,
    /// An author or compiler of the work, or an editor of an anthology or a serial.
    Creator,
    Year,
    /// A subject chosen by hand or assigned by the genre rules.
    Subject,
}

/// What the rules decide for a draft: the form and the subjects with the classification behind
/// each, and whether the edition is a translation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct RuleResults {
    pub form: Option<Form>,
    pub subjects: Vec<WorkSubject>,
    pub is_translation: bool,
}

/// An archived file item that an inbox file duplicates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Duplicate {
    pub item: ItemId,
    /// The file's name in the archive root.
    pub file: String,
    /// The format name, such as `epub`.
    pub format: String,
    pub byte_size: u64,
    /// Whether the inbox file has the archived file's SHA-256, or that of the inbox file it was
    /// made from; an identical file is never filed.
    pub identical: bool,
}

impl Duplicate {
    #[must_use]
    pub fn of(item: ItemId, file: ItemFile, identical: bool) -> Self {
        Self {
            item,
            file: file.path,
            format: file.format,
            byte_size: file.byte_size,
            identical,
        }
    }
}

impl Proposal {
    /// The score of the top candidate, or 0 without candidates.
    #[must_use]
    pub fn top_score(&self) -> f64 {
        self.candidates
            .first()
            .map_or(0.0, |candidate| candidate.score.total)
    }
}

/// The metadata embedded in an inbox file and the ISBNs found in it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct FileFacts {
    /// The format name, such as `epub`.
    pub format: String,
    pub title: Option<String>,
    pub subtitle: Option<String>,
    /// The names of the creators and contributors in the order the file lists them.
    pub creators: Vec<String>,
    pub language: Option<String>,
    pub publisher: Option<String>,
    pub date: Option<String>,
    pub identifiers: Vec<Identifier>,
    /// The valid ISBN-13s from the metadata, the file name, or the text.
    pub isbns: Vec<String>,
}

impl FileFacts {
    #[must_use]
    pub fn new(format: &str, embedded: &Metadata, isbns: Vec<String>) -> Self {
        Self {
            format: format.to_owned(),
            title: embedded.title.clone(),
            subtitle: embedded.subtitle.clone(),
            creators: embedded
                .creators
                .iter()
                .map(|creator| creator.name.clone())
                .collect(),
            language: embedded.language.clone(),
            publisher: embedded.publisher.clone(),
            date: embedded.date.clone(),
            identifiers: embedded.identifiers.clone(),
            isbns,
        }
    }
}

/// A candidate with its score against the file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ScoredCandidate {
    pub score: CandidateScore,
    pub draft: Draft,
    /// The sources that described the candidate, in order of precedence.
    #[serde(default)]
    pub sources: Vec<SourceName>,
}

/// The components of a score, each from 0 to 1, and their weighted total.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct CandidateScore {
    pub total: f64,
    pub identifier: f64,
    pub title: f64,
    pub creators: f64,
    pub year: f64,
}

impl From<Score> for CandidateScore {
    fn from(score: Score) -> Self {
        Self {
            total: score.total,
            identifier: score.identifier,
            title: score.title,
            creators: score.creators,
            year: score.year,
        }
    }
}

/// A catalogue entry before it is filed: the work, the edition, and the item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Draft {
    pub work: WorkDraft,
    pub edition: EditionDraft,
    pub item: ItemDraft,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct WorkDraft {
    /// The English title where one is known, else the original title.
    pub preferred_title: String,
    /// The title in the original language.
    #[serde(default)]
    pub original_title: Option<String>,
    /// The variant and translated titles that the sources give.
    #[serde(default)]
    pub titles: Vec<WorkTitle>,
    #[serde(default)]
    pub original_language: Option<String>,
    #[serde(default)]
    pub first_published: Option<String>,
    pub work_type: WorkType,
    /// A form key chosen by hand; the genre rules choose the form when it is absent.
    #[serde(default)]
    pub form: Option<String>,
    /// Subject keys assigned by hand, beside those that the genre rules assign.
    #[serde(default)]
    pub subjects: Vec<String>,
    /// The work's contributors, whose roles are `aut`, `com`, `att`, or `dub`.
    #[serde(default)]
    pub contributors: Vec<ContributorDraft>,
    #[serde(default)]
    #[schema(value_type = Object)]
    pub fields: FieldValues,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct EditionDraft {
    /// The title as printed, in the source's case.
    pub title_proper: String,
    #[serde(default)]
    pub subtitle: Option<String>,
    /// The count of leading characters that sorting skips. Without one, saving the draft counts
    /// the leading article of the title proper in the edition's language.
    #[serde(default)]
    pub non_filing: Option<u32>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub translated_from: Option<String>,
    #[serde(default)]
    pub publisher: Option<String>,
    #[serde(default)]
    pub place: Option<String>,
    #[serde(default)]
    pub year: Option<i32>,
    #[serde(default)]
    pub edition_statement: Option<String>,
    #[serde(default)]
    pub pages: Option<u32>,
    /// Whether the edition is a translation, as a person decided; without a value, the rules
    /// decide from the edition's language, the work's original language, and the translators.
    #[serde(default)]
    pub is_translation: Option<bool>,
    #[serde(default)]
    pub series: Option<Series>,
    #[serde(default)]
    pub identifiers: Vec<Identifier>,
    #[serde(default)]
    pub classifications: Vec<Classification>,
    /// The edition's contributors, whose roles are every role but the work's.
    #[serde(default)]
    pub contributors: Vec<ContributorDraft>,
    /// The volume or issue that the item carries.
    #[serde(default)]
    pub part: Option<Part>,
    /// The URL of a cover image, such as one that Open Library serves.
    #[serde(default)]
    pub cover_url: Option<String>,
    #[serde(default)]
    #[schema(value_type = Object)]
    pub fields: FieldValues,
}

/// A person or body to match to a stored agent, or to store as a new one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ContributorDraft {
    /// The name as the source or the file gives it.
    pub name: String,
    pub role: Option<Role>,
    /// The LC authorized access point, such as `Spengler, Oswald, 1880-1936`.
    #[serde(default)]
    pub authorized_name: Option<String>,
    #[serde(default)]
    pub lc_uri: Option<String>,
    #[serde(default)]
    pub wikidata_id: Option<String>,
}

impl From<&Contributor> for ContributorDraft {
    fn from(contributor: &Contributor) -> Self {
        Self {
            name: contributor.name.clone(),
            role: contributor.role,
            authorized_name: contributor.authorized_name.clone(),
            lc_uri: contributor.lc_uri.clone(),
            wikidata_id: contributor.wikidata_id.clone(),
        }
    }
}

impl From<&Creator> for ContributorDraft {
    fn from(creator: &Creator) -> Self {
        Self {
            name: creator.name.clone(),
            role: creator.role,
            authorized_name: None,
            lc_uri: None,
            wikidata_id: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ItemDraft {
    pub kind: ItemKind,
    #[serde(default)]
    #[schema(value_type = Object)]
    pub fields: FieldValues,
    #[serde(default)]
    pub notes: Option<String>,
}

impl ItemDraft {
    #[must_use]
    pub fn new(kind: ItemKind) -> Self {
        Self {
            kind,
            fields: FieldValues::new(),
            notes: None,
        }
    }
}

impl Draft {
    /// The draft of a candidate, with its titles normalised and resolved by the title rules. A
    /// person without a role is an author when the work names them; each person goes to the work
    /// or the edition by the level of their role.
    #[must_use]
    pub fn from_candidate(candidate: &Candidate, item: ItemDraft) -> Self {
        let work = &candidate.work;
        let edition = &candidate.edition;
        let people = work
            .creators
            .iter()
            .map(|creator| ContributorDraft {
                role: creator.role.or(Some(Role::Author)),
                ..ContributorDraft::from(creator)
            })
            .chain(edition.contributors.iter().map(ContributorDraft::from));
        let (work_people, edition_people) = by_level(people);
        let source_title = edition
            .title
            .clone()
            .or_else(|| work.title.clone())
            .or_else(|| work.original_title.clone())
            .unwrap_or_default();
        let language = edition.language.as_deref();
        let parts = title::normalize(&source_title, edition.subtitle.as_deref(), language);
        let has_translator = edition_people
            .iter()
            .any(|person| person.role == Some(Role::Translator));
        let editions = [EditionTitle {
            title: &parts.title,
            language,
            is_translation: title::is_translation(
                language,
                work.original_language.as_deref(),
                has_translator,
            ),
        }];
        let titles = title::resolve(&TitleSources {
            original_title: work.original_title.as_deref(),
            original_language: work.original_language.as_deref(),
            variants: &work.titles,
            editions: &editions,
        });
        let mut classifications = edition.classifications.clone();
        classifications.extend(work.classifications.iter().cloned());
        Self {
            work: WorkDraft {
                preferred_title: titles
                    .as_ref()
                    .map_or_else(|| parts.title.clone(), |titles| titles.preferred.clone()),
                original_title: titles.and_then(|titles| titles.original),
                titles: work.titles.clone(),
                original_language: work.original_language.clone(),
                first_published: work.first_published.clone(),
                work_type: WorkType::Monograph,
                form: None,
                subjects: Vec::new(),
                contributors: work_people,
                fields: FieldValues::new(),
            },
            edition: EditionDraft {
                non_filing: Some(naming::non_filing(&parts.title, language)),
                title_proper: parts.title,
                subtitle: parts.subtitle,
                language: edition.language.clone(),
                translated_from: work.original_language.clone(),
                publisher: edition.publisher.clone(),
                place: edition.place.clone(),
                year: edition.year,
                edition_statement: edition.edition_statement.clone(),
                pages: edition.pages,
                is_translation: None,
                series: edition.series.clone(),
                identifiers: edition.identifiers.clone(),
                classifications,
                contributors: edition_people,
                part: None,
                cover_url: edition.cover_url.clone(),
                fields: FieldValues::new(),
            },
            item,
        }
    }

    /// The draft of a file that no source identified, from its embedded metadata, with
    /// `fallback_title` as the title when the file has none, normalised by the title rules. A
    /// creator without a role is an author.
    #[must_use]
    pub fn from_embedded(embedded: &Metadata, fallback_title: &str, item: ItemDraft) -> Self {
        let language = embedded.language.as_deref();
        let parts = title::normalize(
            embedded.title.as_deref().unwrap_or(fallback_title),
            embedded.subtitle.as_deref(),
            language,
        );
        let people = embedded.creators.iter().map(|creator| ContributorDraft {
            role: creator.role.or(Some(Role::Author)),
            ..ContributorDraft::from(creator)
        });
        let (work_people, edition_people) = by_level(people);
        Self {
            work: WorkDraft {
                preferred_title: parts.title.clone(),
                original_title: None,
                titles: Vec::new(),
                original_language: None,
                first_published: None,
                work_type: WorkType::Monograph,
                form: None,
                subjects: Vec::new(),
                contributors: work_people,
                fields: FieldValues::new(),
            },
            edition: EditionDraft {
                non_filing: Some(naming::non_filing(&parts.title, language)),
                title_proper: parts.title,
                subtitle: parts.subtitle,
                language: embedded.language.clone(),
                translated_from: None,
                publisher: embedded.publisher.clone(),
                place: None,
                year: embedded.date.as_deref().and_then(year),
                edition_statement: None,
                pages: None,
                is_translation: None,
                series: embedded.series.clone(),
                identifiers: embedded.identifiers.clone(),
                classifications: Vec::new(),
                contributors: edition_people,
                part: None,
                cover_url: None,
                fields: FieldValues::new(),
            },
            item,
        }
    }
}

impl Draft {
    /// Makes the draft describe an audiobook edition of its work from the tags of its audio
    /// files, `embedded`: the work is an audio work; the edition has the identifiers and the
    /// publisher that the tags name and none of a printed edition, the tags' year or else the
    /// draft's, no page count, place, or edition statement, and the tags' narrators beside its
    /// other contributors.
    pub fn for_audiobook(&mut self, embedded: &Metadata) {
        self.work.work_type = WorkType::Audio;
        let edition = &mut self.edition;
        edition.identifiers.clone_from(&embedded.identifiers);
        edition.publisher.clone_from(&embedded.publisher);
        edition.year = embedded.date.as_deref().and_then(year).or(edition.year);
        edition.pages = None;
        edition.place = None;
        edition.edition_statement = None;
        let narrators = embedded
            .creators
            .iter()
            .filter(|creator| creator.role == Some(Role::Narrator))
            .map(ContributorDraft::from);
        for narrator in narrators {
            let named = edition
                .contributors
                .iter()
                .any(|person| person.role == narrator.role && person.name == narrator.name);
            if !named {
                edition.contributors.push(narrator);
            }
        }
    }
}

impl EditionDraft {
    /// The non-filing count that the draft gives, or else the count of the leading article of
    /// the title proper in the edition's language.
    #[must_use]
    pub fn non_filing_count(&self) -> u32 {
        self.non_filing
            .unwrap_or_else(|| naming::non_filing(&self.title_proper, self.language.as_deref()))
    }

    /// Whether the edition is a translation and who decided it: the person's choice, or else
    /// the rule over the edition's language, the work's `original_language`, and the translators.
    #[must_use]
    pub fn translation(&self, original_language: Option<&str>) -> (bool, AssignmentSource) {
        match self.is_translation {
            Some(chosen) => (chosen, AssignmentSource::Manual),
            None => (
                title::is_translation(
                    self.language.as_deref(),
                    original_language,
                    self.contributors
                        .iter()
                        .any(|person| person.role == Some(Role::Translator)),
                ),
                AssignmentSource::Rule,
            ),
        }
    }
}

/// Splits people into the work's, whose roles are work-level, and the edition's, which have
/// every other role or none.
fn by_level(
    people: impl Iterator<Item = ContributorDraft>,
) -> (Vec<ContributorDraft>, Vec<ContributorDraft>) {
    people.partition(|person| person.role.is_some_and(Role::is_work_level))
}

impl Draft {
    /// Replaces each value of the draft that `details` gives with a different value: the
    /// edition's title, subtitle, publisher, and year, and the work's authors when their names
    /// differ. A new title's leading article is counted again.
    pub fn take_details(&mut self, details: &CaptureDetails) {
        let edition = &mut self.edition;
        if let Some(title) = non_blank(details.title.as_deref())
            && title != edition.title_proper
        {
            title.clone_into(&mut edition.title_proper);
            edition.non_filing = Some(naming::non_filing(title, edition.language.as_deref()));
        }
        if let Some(subtitle) = non_blank(details.subtitle.as_deref()) {
            edition.subtitle = Some(subtitle.to_owned());
        }
        if let Some(publisher) = non_blank(details.publisher.as_deref()) {
            edition.publisher = Some(publisher.to_owned());
        }
        if details.year.is_some() {
            edition.year = details.year;
        }
        let creators: Vec<&str> = details
            .creators
            .iter()
            .filter_map(|name| non_blank(Some(name)))
            .collect();
        let authors: Vec<&str> = self
            .work
            .contributors
            .iter()
            .map(|person| person.name.as_str())
            .collect();
        if !creators.is_empty() && creators != authors {
            self.work.contributors = creators
                .into_iter()
                .map(|name| ContributorDraft {
                    name: name.to_owned(),
                    role: Some(Role::Author),
                    authorized_name: None,
                    lc_uri: None,
                    wikidata_id: None,
                })
                .collect();
        }
    }
}

fn non_blank(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|text| !text.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::edition::IdentifierScheme;
    use crate::sources::{EditionRecord, WorkRecord};

    fn names(people: &[ContributorDraft]) -> Vec<(&str, Option<Role>)> {
        people
            .iter()
            .map(|person| (person.name.as_str(), person.role))
            .collect()
    }

    #[test]
    fn capture_details_replace_only_the_values_they_give_differently() {
        let authorized = ContributorDraft {
            authorized_name: Some("Spengler, Oswald, 1880-1936".into()),
            ..ContributorDraft::from(&Creator {
                name: "Oswald Spengler".into(),
                role: Some(Role::Author),
                file_as: None,
            })
        };
        let mut base = Draft::from_embedded(
            &Metadata {
                title: Some("The decline of the West".into()),
                publisher: Some("Knopf".into()),
                date: Some("1926".into()),
                language: Some("eng".into()),
                ..Metadata::default()
            },
            "",
            ItemDraft::new(ItemKind::Physical),
        );
        base.work.contributors = vec![authorized];
        let details = |title: &str, creators: &[&str], year| CaptureDetails {
            title: Some(title.into()),
            subtitle: None,
            creators: creators.iter().map(|&name| name.into()).collect(),
            publisher: Some(" ".into()),
            year,
        };
        let cases = [
            (
                details("The decline of the West", &["Oswald Spengler"], None),
                (
                    "The decline of the West",
                    4,
                    Some(1926),
                    Some("Spengler, Oswald, 1880-1936"),
                ),
            ),
            (
                details("Decline", &[" ", "Oswald Spengler"], Some(1962)),
                (
                    "Decline",
                    0,
                    Some(1962),
                    Some("Spengler, Oswald, 1880-1936"),
                ),
            ),
            (
                details("  ", &["O. Spengler"], None),
                ("The Decline of the West", 4, Some(1926), None),
            ),
        ];
        for (given, expected) in cases {
            let mut draft = base.clone();
            draft.take_details(&given);
            assert_eq!(
                (
                    draft.edition.title_proper.as_str(),
                    draft.edition.non_filing.unwrap(),
                    draft.edition.year,
                    draft.work.contributors[0].authorized_name.as_deref(),
                ),
                expected,
                "{given:?}"
            );
            assert_eq!(draft.edition.publisher.as_deref(), Some("Knopf"));
        }
    }

    #[test]
    fn a_candidate_puts_each_person_at_the_level_of_their_role() {
        let candidate = Candidate {
            work: WorkRecord {
                original_title: Some("Untergang des Abendlandes".into()),
                original_language: Some("ger".into()),
                creators: vec![
                    Contributor::new("Spengler, Oswald", None),
                    Contributor::new("Werner, Helmut", Some(Role::Editor)),
                ],
                classifications: vec![Classification {
                    scheme: crate::core::model::edition::ClassificationScheme::WikidataGenre,
                    value: "treatise".into(),
                    source: None,
                }],
                ..WorkRecord::default()
            },
            edition: EditionRecord {
                title: Some("The decline of the West".into()),
                language: Some("eng".into()),
                year: Some(1991),
                cover_url: Some("https://covers.test/b/id/121686-L.jpg".into()),
                contributors: vec![
                    Contributor::new("Atkinson, Charles Francis", Some(Role::Translator)),
                    Contributor::new("Helps, Arthur", None),
                    Contributor::new("Snorri Sturluson", Some(Role::AttributedName)),
                ],
                identifiers: vec![Identifier {
                    scheme: IdentifierScheme::Isbn13,
                    value: "9780195066340".into(),
                }],
                ..EditionRecord::default()
            },
            sources: vec![SourceName::Loc],
        };
        let draft = Draft::from_candidate(&candidate, ItemDraft::new(ItemKind::File));
        assert_eq!(
            (
                draft.work.preferred_title.as_str(),
                draft.work.original_title.as_deref(),
                draft.edition.title_proper.as_str(),
                draft.edition.non_filing,
                draft.edition.cover_url.as_deref(),
                draft.edition.translated_from.as_deref(),
                draft.edition.classifications.len(),
                names(&draft.work.contributors),
                names(&draft.edition.contributors),
            ),
            (
                "The Decline of the West",
                Some("Untergang des Abendlandes"),
                "The Decline of the West",
                Some(4),
                Some("https://covers.test/b/id/121686-L.jpg"),
                Some("ger"),
                1,
                vec![
                    ("Spengler, Oswald", Some(Role::Author)),
                    ("Snorri Sturluson", Some(Role::AttributedName)),
                ],
                vec![
                    ("Werner, Helmut", Some(Role::Editor)),
                    ("Atkinson, Charles Francis", Some(Role::Translator)),
                    ("Helps, Arthur", None),
                ],
            )
        );
    }

    #[test]
    fn an_audiobook_draft_keeps_the_work_and_takes_the_edition_from_the_tags() {
        let mut printed = Draft::from_candidate(
            &Candidate {
                work: WorkRecord {
                    title: Some("The Iliad".into()),
                    creators: vec![Contributor::new("Homer", None)],
                    ..WorkRecord::default()
                },
                edition: EditionRecord {
                    title: Some("The Iliad".into()),
                    publisher: Some("Penguin".into()),
                    place: Some("New York".into()),
                    year: Some(1990),
                    pages: Some(683),
                    contributors: vec![
                        Contributor::new("Robert Fagles", Some(Role::Translator)),
                        Contributor::new("Derek Jacobi", Some(Role::Narrator)),
                    ],
                    identifiers: vec![Identifier {
                        scheme: IdentifierScheme::Isbn13,
                        value: "9780140445923".into(),
                    }],
                    ..EditionRecord::default()
                },
                sources: vec![SourceName::OpenLibrary],
            },
            ItemDraft::new(ItemKind::File),
        );
        let narrator = |name: &str| Creator {
            name: name.into(),
            role: Some(Role::Narrator),
            file_as: None,
        };
        let asin = Identifier {
            scheme: IdentifierScheme::Asin,
            value: "B002V0QK4C".into(),
        };
        let cases = [
            (
                Metadata {
                    creators: vec![narrator("Derek Jacobi"), narrator("Alex Jennings")],
                    identifiers: vec![asin.clone()],
                    publisher: Some("Penguin Audio".into()),
                    date: Some("1992".into()),
                    ..Metadata::default()
                },
                (Some("Penguin Audio"), Some(1992), vec![asin]),
                vec![
                    ("Robert Fagles", Some(Role::Translator)),
                    ("Derek Jacobi", Some(Role::Narrator)),
                    ("Alex Jennings", Some(Role::Narrator)),
                ],
            ),
            (
                Metadata::default(),
                (None, Some(1990), vec![]),
                vec![
                    ("Robert Fagles", Some(Role::Translator)),
                    ("Derek Jacobi", Some(Role::Narrator)),
                ],
            ),
        ];
        for (embedded, edition, people) in cases {
            let mut draft = printed.clone();
            draft.for_audiobook(&embedded);
            assert_eq!(
                (
                    draft.work.work_type,
                    names(&draft.work.contributors),
                    (
                        draft.edition.publisher.as_deref(),
                        draft.edition.year,
                        draft.edition.identifiers.clone(),
                    ),
                    (draft.edition.pages, draft.edition.place.as_deref()),
                    names(&draft.edition.contributors),
                ),
                (
                    WorkType::Audio,
                    vec![("Homer", Some(Role::Author))],
                    edition,
                    (None, None),
                    people,
                )
            );
        }
        printed.for_audiobook(&Metadata::default());
        assert_eq!(printed.work.preferred_title, "The Iliad");
    }

    #[test]
    fn a_candidate_without_titles_takes_the_other_title() {
        let cases = [
            (Some("Work"), None, ("Work", "Work")),
            (None, Some("Edition"), ("Edition", "Edition")),
            (None, None, ("", "")),
        ];
        for (work_title, edition_title, (work, edition)) in cases {
            let candidate = Candidate {
                work: WorkRecord {
                    title: work_title.map(String::from),
                    ..WorkRecord::default()
                },
                edition: EditionRecord {
                    title: edition_title.map(String::from),
                    ..EditionRecord::default()
                },
                sources: vec![],
            };
            let draft = Draft::from_candidate(&candidate, ItemDraft::new(ItemKind::File));
            assert_eq!(
                (
                    draft.work.preferred_title.as_str(),
                    draft.edition.title_proper.as_str()
                ),
                (work, edition),
                "{work_title:?} {edition_title:?}"
            );
        }
    }

    #[test]
    fn embedded_metadata_drafts_an_entry_with_the_file_name_as_a_fallback_title() {
        let embedded = Metadata {
            creators: vec![
                Creator {
                    name: "Oswald Spengler".into(),
                    role: None,
                    file_as: Some("Spengler, Oswald".into()),
                },
                Creator {
                    name: "Charles Francis Atkinson".into(),
                    role: Some(Role::Translator),
                    file_as: None,
                },
            ],
            date: Some("1926-05-01".into()),
            ..Metadata::default()
        };
        let draft = Draft::from_embedded(&embedded, "decline", ItemDraft::new(ItemKind::File));
        assert_eq!(
            (
                draft.work.preferred_title.as_str(),
                draft.edition.year,
                names(&draft.work.contributors),
                names(&draft.edition.contributors),
            ),
            (
                "decline",
                Some(1926),
                vec![("Oswald Spengler", Some(Role::Author))],
                vec![("Charles Francis Atkinson", Some(Role::Translator))],
            )
        );
    }

    #[test]
    fn a_proposal_reads_back_from_its_json() {
        let draft = Draft::from_embedded(
            &Metadata::default(),
            "title",
            ItemDraft::new(ItemKind::Physical),
        );
        let proposal = Proposal {
            file: None,
            candidates: vec![ScoredCandidate {
                score: CandidateScore {
                    total: 0.5,
                    identifier: 1.0,
                    title: 0.3,
                    creators: 0.0,
                    year: 0.0,
                },
                draft: draft.clone(),
                sources: vec![SourceName::Loc, SourceName::OpenLibrary],
            }],
            draft,
            write_block: Some(WriteBlock::Signed),
            lookup_errors: vec!["requesting x".into()],
            duplicate: Some(Duplicate {
                item: ItemId("k2m9qd".into()),
                file: "Spengler, Oswald - The Decline of the West (1991) [k2m9qd].pdf".into(),
                format: "pdf".into(),
                byte_size: 4096,
                identical: false,
            }),
            copies: 2,
            missing: vec![DraftField::Creator, DraftField::Subject],
            rules: RuleResults {
                form: Some(Form {
                    key: "essay".into(),
                    source: AssignmentSource::Rule,
                    evidence: Some(Classification {
                        scheme: crate::core::model::edition::ClassificationScheme::Lcgft,
                        value: "Essays".into(),
                        source: Some("loc".into()),
                    }),
                }),
                subjects: vec![],
                is_translation: true,
            },
        };
        let json = serde_json::to_value(&proposal).unwrap();
        assert_eq!(
            (
                serde_json::from_value::<Proposal>(json.clone()).unwrap(),
                json["write_block"].as_str(),
                proposal.top_score(),
            ),
            (proposal, Some("signed"), 0.5)
        );
    }
}
