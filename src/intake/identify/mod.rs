//! Identification of a file: its ISBN candidates, the merge of every source's records into one
//! candidate, and the score of a candidate against the file's embedded metadata.

pub mod file_name;
pub mod isbns;
pub mod lookup;
pub mod merge;
pub mod score;

use crate::sources::{EditionRecord, SourceName, WorkRecord};

/// The catalogue entry that the sources together describe for one file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Candidate {
    pub work: WorkRecord,
    pub edition: EditionRecord,
    /// The sources whose records the candidate merges, in order of precedence.
    pub sources: Vec<SourceName>,
}

/// The surname and the given names of a personal name, lowercase and transliterated to ASCII,
/// read from the inverted form (`Spengler, Oswald`) or the natural order (`Oswald Spengler`).
#[derive(Debug, Clone, PartialEq, Eq)]
struct NameKey {
    surname: String,
    given: Vec<String>,
}

impl NameKey {
    fn parse(name: &str) -> Option<Self> {
        let words = |text: &str| -> Vec<String> {
            deunicode::deunicode(text)
                .to_lowercase()
                .split(|c: char| !c.is_ascii_alphabetic())
                .filter(|word| !word.is_empty())
                .map(str::to_owned)
                .collect()
        };
        let (surname, given) = if let Some((surname, rest)) = name.split_once(',') {
            let given = rest.split(',').next().unwrap_or_default();
            (words(surname).join(" "), words(given))
        } else {
            let mut all = words(name);
            let surname = all.pop()?;
            (surname, all)
        };
        (!surname.is_empty()).then_some(Self { surname, given })
    }

    /// How closely two names agree, or `None` when they name different people: the surnames
    /// must be equal, and each given name must equal the one at the same position in the other
    /// name or be its initial. An equal given name counts 2 and an initial counts 1.
    fn agreement(&self, other: &Self) -> Option<usize> {
        if self.surname != other.surname {
            return None;
        }
        self.given
            .iter()
            .zip(&other.given)
            .map(|(a, b)| {
                let initial = |short: &str, long: &str| short.len() == 1 && long.starts_with(short);
                if a == b {
                    Some(2)
                } else if initial(a, b) || initial(b, a) {
                    Some(1)
                } else {
                    None
                }
            })
            .sum()
    }
}

fn same_person(a: &str, b: &str) -> bool {
    agreement(a, b).is_some()
}

fn agreement(a: &str, b: &str) -> Option<usize> {
    NameKey::parse(a)?.agreement(&NameKey::parse(b)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_across_inverted_and_natural_order() {
        let cases = [
            ("Oswald Spengler", "Spengler, Oswald, 1880-1936", true),
            (
                "H. Stuart Hughes",
                "Hughes, H. Stuart (Henry Stuart), 1916-1999",
                true,
            ),
            (
                "Charles Francis Atkinson",
                "Atkinson, Charles Francis, 1880-",
                true,
            ),
            ("Snorri Sturluson", "Snorri Sturluson", true),
            ("Spengler", "Spengler, Oswald", true),
            ("Jesse Byock", "Byock, Jesse L.", true),
            ("Émile Zola", "Zola, Emile", true),
            ("O. Spengler", "Spengler, Oswald", true),
            ("Oswald Spengler", "Spengler, Otto", false),
            ("Oswald Spengler", "Spengler, Hans", false),
            ("Helmut Werner", "Werner, Arthur", false),
            ("Oswald Spengler", "Werner, Helmut", false),
            ("", "Spengler, Oswald", false),
        ];
        for (a, b, expected) in cases {
            assert_eq!(same_person(a, b), expected, "{a} / {b}");
        }
    }
}
