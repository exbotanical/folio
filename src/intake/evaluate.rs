//! What the rules decide for a proposal's draft, and the values that automatic intake needs and
//! the draft lacks.

use super::proposal::{Draft, DraftField, Proposal, RuleResults};
use crate::core::config::Config;
use crate::core::genre::EditionFacts;
use crate::core::model::role::Role;
use crate::core::model::subject::{AssignmentSource, WorkSubject};
use crate::core::model::work::{Form, WorkType};

/// Stores on the proposal what the rules decide for its draft and the values it lacks.
pub fn evaluate(proposal: &mut Proposal, config: &Config) {
    proposal.rules = rules(&proposal.draft, config);
    proposal.missing = missing(&proposal.draft, &proposal.rules);
}

/// The form, the rule subjects, and the translation status that the draft gets when it is filed
/// as it is: a form chosen by hand wins over the rules.
#[must_use]
pub fn rules(draft: &Draft, config: &Config) -> RuleResults {
    let classifications = &draft.edition.classifications;
    let subjects = config
        .genres
        .assign(classifications)
        .into_iter()
        .map(|assigned| WorkSubject {
            key: assigned.key.to_owned(),
            label: config
                .genres
                .iter()
                .find(|rule| rule.key == assigned.key)
                .map_or_else(|| assigned.key.to_owned(), |rule| rule.label.clone()),
            source: AssignmentSource::Rule,
            evidence: Some(assigned.evidence),
        })
        .collect();
    let facts = EditionFacts {
        pages: draft.edition.pages,
    };
    let form = match &draft.work.form {
        Some(key) => Some(Form::manual(key)),
        None => config
            .forms
            .choose(draft.work.work_type, classifications, facts)
            .map(|chosen| Form {
                key: chosen.key.to_owned(),
                source: AssignmentSource::Rule,
                evidence: chosen.evidence,
            }),
    };
    let (is_translation, _) = draft
        .edition
        .translation(draft.work.original_language.as_deref());
    RuleResults {
        form,
        subjects,
        is_translation,
    }
}

/// The values that automatic intake needs and the draft lacks: a title; a creator, who is an
/// author or a compiler of the work, or for an anthology or a serial also an editor of the
/// edition; the edition's year; and a subject chosen by hand or assigned by the rules.
#[must_use]
pub fn missing(draft: &Draft, rules: &RuleResults) -> Vec<DraftField> {
    let titled = !draft.work.preferred_title.trim().is_empty()
        && !draft.edition.title_proper.trim().is_empty();
    let creators = draft
        .work
        .contributors
        .iter()
        .any(|person| matches!(person.role, Some(Role::Author | Role::Compiler)));
    let edited =
        matches!(draft.work.work_type, WorkType::Anthology | WorkType::Serial)
            && draft.edition.contributors.iter().any(|person| {
                matches!(person.role, Some(Role::Editor | Role::EditorOfCompilation))
            });
    let subject = !draft.work.subjects.is_empty() || !rules.subjects.is_empty();
    [
        (titled, DraftField::Title),
        (creators || edited, DraftField::Creator),
        (draft.edition.year.is_some(), DraftField::Year),
        (subject, DraftField::Subject),
    ]
    .into_iter()
    .filter(|(present, _)| !present)
    .map(|(_, field)| field)
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::test_config;
    use crate::core::model::edition::{Classification, ClassificationScheme};
    use crate::core::model::item::ItemKind;
    use crate::formats::Metadata;
    use crate::intake::proposal::{ContributorDraft, ItemDraft};

    fn person(name: &str, role: Role) -> ContributorDraft {
        ContributorDraft {
            name: name.into(),
            role: Some(role),
            authorized_name: None,
            lc_uri: None,
            wikidata_id: None,
        }
    }

    fn lcsh(value: &str) -> Classification {
        Classification {
            scheme: ClassificationScheme::Lcsh,
            value: value.into(),
            source: Some("loc".into()),
        }
    }

    fn draft() -> Draft {
        let mut draft = Draft::from_embedded(
            &Metadata {
                title: Some("Revolt against the modern world".into()),
                language: Some("eng".into()),
                date: Some("1995".into()),
                ..Metadata::default()
            },
            "",
            ItemDraft::new(ItemKind::File),
        );
        draft.work.contributors = vec![person("Julius Evola", Role::Author)];
        draft.edition.classifications = vec![lcsh("History--Philosophy")];
        draft
    }

    #[test]
    fn missing_lists_the_values_that_automatic_intake_needs() {
        let config = test_config();
        let complete = draft();
        let mut bare = draft();
        bare.work.contributors.clear();
        bare.edition.year = None;
        bare.edition.classifications.clear();
        let mut anthology = bare.clone();
        anthology.work.work_type = WorkType::Anthology;
        anthology.edition.contributors = vec![person("Editor, A.", Role::Editor)];
        anthology.work.subjects = vec!["philosophy".into()];
        let mut edited_book = anthology.clone();
        edited_book.work.work_type = WorkType::Monograph;
        let mut untitled = complete.clone();
        untitled.work.preferred_title = " ".into();
        let cases = [
            (complete, vec![]),
            (
                bare,
                vec![DraftField::Creator, DraftField::Year, DraftField::Subject],
            ),
            (anthology, vec![DraftField::Year]),
            (edited_book, vec![DraftField::Creator, DraftField::Year]),
            (untitled, vec![DraftField::Title]),
        ];
        for (draft, expected) in cases {
            let rules = rules(&draft, &config);
            assert_eq!(missing(&draft, &rules), expected, "{:?}", draft.work);
        }
    }

    #[test]
    fn rules_report_the_form_subjects_and_translation_with_their_evidence() {
        let config = test_config();
        let mut translated = draft();
        translated.work.original_language = Some("ita".into());
        let mut chosen = draft();
        chosen.work.form = Some("essay".into());
        chosen.edition.is_translation = Some(true);
        let results = [
            rules(&draft(), &config),
            rules(&translated, &config),
            rules(&chosen, &config),
        ];
        let summary: Vec<_> = results
            .iter()
            .map(|result| {
                (
                    result
                        .form
                        .as_ref()
                        .map(|form| (form.key.as_str(), form.unverified())),
                    result
                        .subjects
                        .iter()
                        .map(|subject| (subject.key.as_str(), subject.evidence.clone()))
                        .collect::<Vec<_>>(),
                    result.is_translation,
                )
            })
            .collect();
        let history = vec![(
            "philosophy/history-culture",
            Some(lcsh("History--Philosophy")),
        )];
        assert_eq!(
            summary,
            [
                (Some(("nonfiction", true)), history.clone(), false),
                (Some(("nonfiction", true)), history.clone(), true),
                (Some(("essay", false)), history, true),
            ]
        );
    }
}
