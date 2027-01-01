//! The default user fields, subject tree, and form vocabulary.

use crate::core::fields::{AppliesTo, FieldEntry, FieldTypeName};
use crate::core::genre::{FormEntry, FormsEntry, GenresEntry, SubjectEntry};

/// The IOBA grades, which apply to a book and to its dust jacket separately.
const CONDITION_GRADES: [&str; 7] = [
    "as_new",
    "fine",
    "near_fine",
    "very_good",
    "good",
    "fair",
    "poor",
];
const BINDINGS: [&str; 5] = ["hardcover", "paperback", "stapled", "sewn", "loose"];

/// The copy fields of physical items. Inscription, jacket condition, provenance, and copy
/// number are defined and disabled.
#[must_use]
pub fn fields() -> Vec<FieldEntry> {
    let field = |name: &str, type_name, label: &str, enabled| FieldEntry {
        name: name.to_owned(),
        applies_to: AppliesTo::Physical,
        type_name,
        values: None,
        label: Some(label.to_owned()),
        enabled,
    };
    let grades = || Some(CONDITION_GRADES.map(String::from).to_vec());
    vec![
        FieldEntry {
            values: grades(),
            ..field("condition", FieldTypeName::Enum, "Condition", true)
        },
        FieldEntry {
            values: grades(),
            ..field(
                "jacket_condition",
                FieldTypeName::Enum,
                "Jacket condition",
                false,
            )
        },
        FieldEntry {
            values: Some(BINDINGS.map(String::from).to_vec()),
            ..field("binding", FieldTypeName::Enum, "Binding", true)
        },
        field("acquired_at", FieldTypeName::Date, "Acquired at", true),
        field("acquired_from", FieldTypeName::Text, "Acquired from", true),
        field("price", FieldTypeName::Money, "Price", true),
        field("signed", FieldTypeName::Boolean, "Signed", true),
        field("inscribed", FieldTypeName::Boolean, "Inscribed", false),
        field("provenance", FieldTypeName::Text, "Provenance", false),
        field("copy_number", FieldTypeName::Integer, "Copy number", false),
    ]
}

/// A subject node: its key, label, LCC ranges, and LCSH headings.
type SubjectSeed = (
    &'static str,
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
);

/// A form: its key, label, LCGFT terms, LCSH form subdivisions, and Wikidata genres.
type FormSeed = (
    &'static str,
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
    &'static [&'static str],
);

const SUBJECTS: [SubjectSeed; 21] = [
    ("philosophy", "Philosophy", &["B-BJ"], &[]),
    (
        "philosophy/history-of-philosophy",
        "History of Philosophy",
        &["B69-5802"],
        &[],
    ),
    (
        "philosophy/metaphysics-epistemology",
        "Metaphysics & Epistemology",
        &["BD"],
        &["Metaphysics", "Knowledge, Theory of"],
    ),
    ("philosophy/ethics", "Ethics", &["BJ"], &["Ethics"]),
    (
        "philosophy/history-culture",
        "Philosophy of History & Culture",
        &["CB3-482"],
        &["History--Philosophy", "Civilization--History"],
    ),
    ("history", "History", &["C", "D-F"], &[]),
    (
        "history/ancient-classical",
        "Ancient & Classical",
        &["D51-90", "DE", "DF", "DG"],
        &[],
    ),
    (
        "history/medieval-norse",
        "Medieval & Norse World",
        &["D111-203", "DL"],
        &["Vikings", "Northmen"],
    ),
    (
        "history/modern-europe",
        "Modern Europe",
        &["D204-", "DA-DR"],
        &[],
    ),
    (
        "history/civilizations",
        "Civilizations & World History",
        &["CB", "D1-24.5"],
        &[],
    ),
    ("political-theory", "Political Theory", &["JA", "JC"], &[]),
    (
        "political-theory/state-sovereignty",
        "The State & Sovereignty",
        &["JC11-605"],
        &[],
    ),
    (
        "political-theory/socialism-anarchism",
        "Socialism & Anarchism",
        &["HX"],
        &["Anarchism", "Socialism"],
    ),
    (
        "political-theory/conservatism-reaction",
        "Conservatism & Reaction",
        &[],
        &["Conservatism"],
    ),
    ("religion-myth", "Religion & Myth", &["BL-BX"], &[]),
    (
        "religion-myth/norse-germanic",
        "Norse & Germanic",
        &["BL830-875"],
        &["Mythology, Norse"],
    ),
    (
        "religion-myth/christianity",
        "Christianity",
        &["BR-BX"],
        &[],
    ),
    ("literature", "Literature", &["P"], &[]),
    ("literature/russian", "Russian", &["PG3000-3493"], &[]),
    (
        "literature/old-norse-icelandic",
        "Old Norse & Icelandic",
        &["PT7101-7338"],
        &[],
    ),
    (
        "literature/english-american",
        "English & American",
        &["PR", "PS"],
        &[],
    ),
];

const FORMS: [FormSeed; 10] = [
    ("treatise", "Treatise", &[], &[], &[]),
    ("essay", "Essay", &["Essays"], &[], &["essay"]),
    ("polemic", "Polemic", &["Polemics", "Manifestos"], &[], &[]),
    (
        "pamphlet",
        "Pamphlet",
        &["Pamphlets", "Tracts (Ephemera)"],
        &[],
        &[],
    ),
    ("article", "Article", &[], &[], &[]),
    (
        "novel",
        "Novel",
        &["Novels", "Fiction"],
        &["Fiction"],
        &["novel"],
    ),
    ("poetry", "Poetry", &["Poetry"], &["Poetry"], &[]),
    ("drama", "Drama", &["Drama"], &[], &[]),
    ("zine", "Zine", &["Zines"], &[], &[]),
    ("comic", "Comic", &["Comics (Graphic works)"], &[], &[]),
];

/// The form a monograph gets when no term maps to a form.
const MONOGRAPH_FALLBACK: &str = "treatise";

/// The subject tree with its LCC and LCSH seed rules.
#[must_use]
pub fn genres() -> GenresEntry {
    GenresEntry {
        subjects: SUBJECTS
            .iter()
            .map(|(key, label, lcc, lcsh)| SubjectEntry {
                key: (*key).to_owned(),
                label: (*label).to_owned(),
                lcc: strings(lcc),
                lcsh: strings(lcsh),
            })
            .collect(),
    }
}

/// The form vocabulary with its LCGFT terms, LCSH form subdivisions, and Wikidata genres.
#[must_use]
pub fn forms() -> FormsEntry {
    FormsEntry {
        monograph_fallback: MONOGRAPH_FALLBACK.to_owned(),
        vocabulary: FORMS
            .iter()
            .map(|(key, label, lcgft, subdivisions, wikidata)| FormEntry {
                key: (*key).to_owned(),
                label: (*label).to_owned(),
                lcgft: strings(lcgft),
                lcsh_subdivisions: strings(subdivisions),
                wikidata: strings(wikidata),
            })
            .collect(),
    }
}

fn strings(terms: &[&str]) -> Vec<String> {
    terms.iter().map(ToString::to_string).collect()
}
