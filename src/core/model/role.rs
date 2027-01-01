use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// A MARC relator code that names an agent's part in a work, an edition, or an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, sqlx::Type, Serialize, Deserialize, ToSchema)]
pub enum Role {
    #[sqlx(rename = "aut")]
    #[serde(rename = "aut")]
    Author,
    #[sqlx(rename = "att")]
    #[serde(rename = "att")]
    AttributedName,
    #[sqlx(rename = "dub")]
    #[serde(rename = "dub")]
    DubiousAuthor,
    #[sqlx(rename = "com")]
    #[serde(rename = "com")]
    Compiler,
    #[sqlx(rename = "edc")]
    #[serde(rename = "edc")]
    EditorOfCompilation,
    #[sqlx(rename = "edt")]
    #[serde(rename = "edt")]
    Editor,
    #[sqlx(rename = "trl")]
    #[serde(rename = "trl")]
    Translator,
    #[sqlx(rename = "abr")]
    #[serde(rename = "abr")]
    Abridger,
    #[sqlx(rename = "win")]
    #[serde(rename = "win")]
    WriterOfIntroduction,
    #[sqlx(rename = "wpr")]
    #[serde(rename = "wpr")]
    WriterOfPreface,
    #[sqlx(rename = "wfw")]
    #[serde(rename = "wfw")]
    WriterOfForeword,
    #[sqlx(rename = "waw")]
    #[serde(rename = "waw")]
    WriterOfAfterword,
    #[sqlx(rename = "ill")]
    #[serde(rename = "ill")]
    Illustrator,
    #[sqlx(rename = "pnc")]
    #[serde(rename = "pnc")]
    Penciller,
    #[sqlx(rename = "ink")]
    #[serde(rename = "ink")]
    Inker,
    #[sqlx(rename = "clr")]
    #[serde(rename = "clr")]
    Colorist,
    #[sqlx(rename = "ltr")]
    #[serde(rename = "ltr")]
    Letterer,
    #[sqlx(rename = "nrt")]
    #[serde(rename = "nrt")]
    Narrator,
    #[sqlx(rename = "fmo")]
    #[serde(rename = "fmo")]
    FormerOwner,
}

/// Each role with the lowercase labels that sources use for it: the relator term and the
/// wording of Open Library's `contributors[].role`.
const LABELS: [(Role, &[&str]); 19] = [
    (Role::Author, &["author", "writer"]),
    (Role::AttributedName, &["attributed name"]),
    (Role::DubiousAuthor, &["dubious author"]),
    (Role::Compiler, &["compiler", "compiled by"]),
    (Role::EditorOfCompilation, &["editor of compilation"]),
    (Role::Editor, &["editor", "edited by"]),
    (
        Role::Translator,
        &["translator", "translated by", "translation"],
    ),
    (Role::Abridger, &["abridger"]),
    (
        Role::WriterOfIntroduction,
        &["writer of introduction", "introduction"],
    ),
    (Role::WriterOfPreface, &["writer of preface", "preface"]),
    (Role::WriterOfForeword, &["writer of foreword", "foreword"]),
    (
        Role::WriterOfAfterword,
        &["writer of afterword", "afterword"],
    ),
    (Role::Illustrator, &["illustrator", "illustrations"]),
    (Role::Penciller, &["penciller"]),
    (Role::Inker, &["inker"]),
    (Role::Colorist, &["colorist", "colourist"]),
    (Role::Letterer, &["letterer"]),
    (Role::Narrator, &["narrator", "reader"]),
    (Role::FormerOwner, &["former owner"]),
];

impl Role {
    /// The MARC relator code, such as `trl`.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Author => "aut",
            Self::AttributedName => "att",
            Self::DubiousAuthor => "dub",
            Self::Compiler => "com",
            Self::EditorOfCompilation => "edc",
            Self::Editor => "edt",
            Self::Translator => "trl",
            Self::Abridger => "abr",
            Self::WriterOfIntroduction => "win",
            Self::WriterOfPreface => "wpr",
            Self::WriterOfForeword => "wfw",
            Self::WriterOfAfterword => "waw",
            Self::Illustrator => "ill",
            Self::Penciller => "pnc",
            Self::Inker => "ink",
            Self::Colorist => "clr",
            Self::Letterer => "ltr",
            Self::Narrator => "nrt",
            Self::FormerOwner => "fmo",
        }
    }

    /// Whether the role belongs to a work rather than to an edition: author, compiler,
    /// attributed name, and dubious author.
    #[must_use]
    pub fn is_work_level(self) -> bool {
        matches!(
            self,
            Self::Author | Self::Compiler | Self::AttributedName | Self::DubiousAuthor
        )
    }

    /// The role of a MARC relator code, compared without case.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        let code = code.trim();
        LABELS
            .iter()
            .map(|(role, _)| *role)
            .find(|role| role.code().eq_ignore_ascii_case(code))
    }

    /// The role that a relator term or a source's role label names, such as `Translator` or
    /// `Introduction`, compared without case and trailing punctuation.
    #[must_use]
    pub fn from_label(label: &str) -> Option<Self> {
        let label = label
            .trim()
            .trim_end_matches(['.', ',', ':'])
            .to_lowercase();
        LABELS
            .iter()
            .find(|(_, labels)| labels.contains(&label.as_str()))
            .map(|(role, _)| *role)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_role_has_a_distinct_code_that_maps_back_to_it() {
        let mut codes: Vec<&str> = LABELS.iter().map(|(role, _)| role.code()).collect();
        for (role, _) in LABELS {
            assert_eq!(Role::from_code(role.code()), Some(role));
        }
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), LABELS.len());
    }

    #[test]
    fn codes_and_labels_map_to_roles() {
        let cases = [
            (Role::from_code("TRL"), Some(Role::Translator)),
            (Role::from_code(" aut "), Some(Role::Author)),
            (Role::from_code("ctb"), None),
            (Role::from_label("Translator"), Some(Role::Translator)),
            (
                Role::from_label("Introduction"),
                Some(Role::WriterOfIntroduction),
            ),
            (Role::from_label("editor."), Some(Role::Editor)),
            (Role::from_label("Illustrations"), Some(Role::Illustrator)),
            (Role::from_label("Cover design"), None),
            (Role::from_label(""), None),
        ];
        for (index, (actual, expected)) in cases.into_iter().enumerate() {
            assert_eq!(actual, expected, "case {index}");
        }
    }
}
