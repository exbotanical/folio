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

/// A subject node: its key, label, LCC ranges, LCSH headings, and Wikidata main subjects.
type SubjectSeed = (
    &'static str,
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
    &'static [&'static str],
);

/// A form: its key, label, LCGFT terms, LCSH form subdivisions, and Wikidata genres, with the
/// checks that a Wikidata genre must pass.
struct FormSeed {
    key: &'static str,
    label: &'static str,
    lcgft: &'static [&'static str],
    subdivisions: &'static [&'static str],
    wikidata: &'static [&'static str],
    wikidata_lcc: &'static [&'static str],
    wikidata_max_pages: Option<u32>,
    wikidata_min_pages: Option<u32>,
}

const SUBJECTS: [SubjectSeed; 23] = [
    ("philosophy", "Philosophy", &["B-BJ"], &[], &["philosophy"]),
    (
        "philosophy/history-of-philosophy",
        "History of Philosophy",
        &["B69-5802"],
        &[],
        &["history of philosophy"],
    ),
    (
        "philosophy/metaphysics-epistemology",
        "Metaphysics & Epistemology",
        &["BD"],
        &["Metaphysics", "Knowledge, Theory of"],
        &["metaphysics", "epistemology"],
    ),
    (
        "philosophy/ethics",
        "Ethics",
        &["BJ"],
        &["Ethics"],
        &["ethics"],
    ),
    (
        "philosophy/history-culture",
        "Philosophy of History & Culture",
        &["CB3-482"],
        &["History--Philosophy", "Civilization--History"],
        &["philosophy of history"],
    ),
    (
        "philosophy/tradition",
        "Tradition & Traditionalism",
        &[],
        &[
            "Traditionalism",
            "Tradition (Philosophy)",
            "Civilization, Modern--Philosophy",
            "Esoteric philosophy",
        ],
        &["Traditionalist School", "perennial philosophy"],
    ),
    ("history", "History", &["C", "D-F"], &[], &[]),
    (
        "history/ancient-classical",
        "Ancient & Classical",
        &["D51-90", "DE", "DF", "DG"],
        &[],
        &["classical antiquity"],
    ),
    (
        "history/medieval-norse",
        "Medieval & Norse World",
        &["D111-203", "DL"],
        &["Vikings", "Northmen"],
        &["Vikings", "Viking Age"],
    ),
    (
        "history/modern-europe",
        "Modern Europe",
        &["D204-", "DA-DR"],
        &[],
        &[],
    ),
    (
        "history/civilizations",
        "Civilizations & World History",
        &["CB", "D1-24.5"],
        &[],
        &["world history"],
    ),
    (
        "political-theory",
        "Political Theory",
        &["JA", "JC"],
        &[],
        &["political philosophy"],
    ),
    (
        "political-theory/state-sovereignty",
        "The State & Sovereignty",
        &["JC11-605"],
        &[],
        &["sovereignty"],
    ),
    (
        "political-theory/socialism-anarchism",
        "Socialism & Anarchism",
        &["HX"],
        &["Anarchism", "Socialism"],
        &["socialism", "anarchism", "communism"],
    ),
    (
        "political-theory/libertarianism",
        "Libertarianism & Anarcho-Capitalism",
        &["HB95-95"],
        &[
            "Anarcho-capitalism",
            "Libertarianism",
            "Free enterprise",
            "Laissez-faire",
        ],
        &["anarcho-capitalism", "libertarianism"],
    ),
    (
        "political-theory/conservatism-reaction",
        "Conservatism & Reaction",
        &[],
        &["Conservatism"],
        &["conservatism"],
    ),
    (
        "religion-myth",
        "Religion & Myth",
        &["BL-BX"],
        &[],
        &["religion"],
    ),
    (
        "religion-myth/norse-germanic",
        "Norse & Germanic",
        &["BL830-875"],
        &["Mythology, Norse"],
        &["Norse mythology", "Germanic paganism"],
    ),
    (
        "religion-myth/christianity",
        "Christianity",
        &["BR-BX"],
        &[],
        &["Christianity"],
    ),
    ("literature", "Literature", &["P"], &[], &[]),
    ("literature/russian", "Russian", &["PG3000-3493"], &[], &[]),
    (
        "literature/old-norse-icelandic",
        "Old Norse & Icelandic",
        &["PT7101-7338"],
        &[],
        &["Old Norse literature"],
    ),
    (
        "literature/english-american",
        "English & American",
        &["PR", "PS"],
        &[],
        &[],
    ),
];

/// The LCC class of language and literature, within which a Wikidata genre of fiction or verse
/// maps to a form.
const LITERATURE: &[&str] = &["P"];

const fn seed(key: &'static str, label: &'static str, lcgft: &'static [&'static str]) -> FormSeed {
    FormSeed {
        key,
        label,
        lcgft,
        subdivisions: &[],
        wikidata: &[],
        wikidata_lcc: &[],
        wikidata_max_pages: None,
        wikidata_min_pages: None,
    }
}

const FORMS: [FormSeed; 12] = [
    seed("nonfiction", "Non-fiction", &[]),
    FormSeed {
        wikidata: &["treatise"],
        wikidata_min_pages: Some(TREATISE_MIN_PAGES),
        ..seed("treatise", "Treatise", &["Treatises"])
    },
    FormSeed {
        wikidata: &["essay"],
        wikidata_max_pages: Some(ESSAY_MAX_PAGES),
        ..seed("essay", "Essay", &["Essays"])
    },
    seed("polemic", "Polemic", &["Polemics", "Manifestos"]),
    seed("pamphlet", "Pamphlet", &["Pamphlets", "Tracts (Ephemera)"]),
    seed("article", "Article", &[]),
    FormSeed {
        subdivisions: &["Fiction"],
        wikidata: &["novel"],
        wikidata_lcc: LITERATURE,
        ..seed("novel", "Novel", &["Novels", "Fiction"])
    },
    FormSeed {
        wikidata: &["short story", "short story collection"],
        wikidata_lcc: LITERATURE,
        ..seed("short-stories", "Short stories", &["Short stories"])
    },
    FormSeed {
        subdivisions: &["Poetry"],
        wikidata: &["poetry", "poem", "epic poem"],
        wikidata_lcc: LITERATURE,
        ..seed("poetry", "Poetry", &["Poetry"])
    },
    FormSeed {
        subdivisions: &["Drama"],
        wikidata: &["play", "drama", "tragedy", "comedy"],
        wikidata_lcc: LITERATURE,
        ..seed("drama", "Drama", &["Drama"])
    },
    seed("zine", "Zine", &["Zines"]),
    seed("comic", "Comic", &["Comics (Graphic works)"]),
];

/// The most pages of an edition that a Wikidata `essay` genre is accepted for. Wikidata tags
/// book-length works such as Marx's Capital and Spengler's The Decline of the West as essays.
const ESSAY_MAX_PAGES: u32 = 150;
/// The fewest pages of an edition that a Wikidata `treatise` genre is accepted for.
const TREATISE_MIN_PAGES: u32 = 50;

/// The form a monograph gets when no classification maps to a form; it is unverified.
const MONOGRAPH_FALLBACK: &str = "nonfiction";

/// The subject tree with its LCC, LCSH, and Wikidata seed rules.
#[must_use]
pub fn genres() -> GenresEntry {
    GenresEntry {
        subjects: SUBJECTS
            .iter()
            .map(|(key, label, lcc, lcsh, wikidata)| SubjectEntry {
                key: (*key).to_owned(),
                label: (*label).to_owned(),
                lcc: strings(lcc),
                lcsh: strings(lcsh),
                wikidata: strings(wikidata),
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
            .map(|form| FormEntry {
                key: form.key.to_owned(),
                label: form.label.to_owned(),
                lcgft: strings(form.lcgft),
                lcsh_subdivisions: strings(form.subdivisions),
                wikidata: strings(form.wikidata),
                wikidata_lcc: strings(form.wikidata_lcc),
                wikidata_max_pages: form.wikidata_max_pages,
                wikidata_min_pages: form.wikidata_min_pages,
            })
            .collect(),
    }
}

fn strings(terms: &[&str]) -> Vec<String> {
    terms.iter().map(ToString::to_string).collect()
}
