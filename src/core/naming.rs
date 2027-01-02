//! The archive's filename standard: `<creator> - <title> (<year>)[ - v. NN] [<item id>].<ext>`,
//! restricted to names that exFAT and FAT32 accept.

use crate::core::model::edition::Edition;
use crate::core::model::item::ItemId;
use crate::core::model::work::Work;
use crate::core::title;

/// The longest filename, in bytes of UTF-8, that exFAT, FAT32, and ext4 all accept.
pub const MAX_FILENAME_BYTES: usize = 255;

/// The characters of an item ID: digits and lowercase letters without `i`, `l`, `o`, and `u`.
const ITEM_ID_ALPHABET: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";
const ITEM_ID_LENGTH: usize = 6;

const SEPARATOR: &str = " - ";
const EM_DASH: char = '\u{2014}';

/// Articles, coordinating conjunctions, and prepositions of four or fewer letters, which Chicago
/// title case lowercases unless they start or end the title or a subtitle.
const MINOR_WORDS: [&str; 30] = [
    "a", "amid", "an", "and", "as", "at", "atop", "but", "by", "for", "from", "in", "into", "like",
    "near", "nor", "of", "on", "onto", "or", "over", "per", "than", "the", "till", "to", "unto",
    "upon", "via", "with",
];

/// The initial articles of each language by its ISO 639-1 and 639-2 codes, from the Library of
/// Congress list of initial definite and indefinite articles (MARC 21 Bibliographic, Appendix
/// F), English limited to `the`, `a`, and `an`. An article that ends with an apostrophe is
/// elided and joins the next word.
const ARTICLES: [(&[&str], &[&str]); 5] = [
    (&["en", "eng"], &["the", "a", "an"]),
    (
        &["de", "ger", "deu"],
        &[
            "der", "die", "das", "des", "dem", "den", "ein", "eine", "einer", "eines", "einem",
            "einen", "'s",
        ],
    ),
    (
        &["fr", "fre", "fra"],
        &["le", "la", "les", "l'", "un", "une"],
    ),
    (
        &["es", "spa"],
        &["el", "la", "las", "lo", "los", "un", "una"],
    ),
    (
        &["it", "ita"],
        &[
            "il", "lo", "la", "i", "gli", "gl'", "le", "l'", "un", "uno", "una", "un'",
        ],
    ),
];

/// The values a filename is built from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileName<'a> {
    /// The sort form without dates of the first author; a work without one passes `None`.
    pub creator: Option<&'a str>,
    /// The work's original title, or its preferred title without one, which takes the
    /// creator's place when there is none.
    pub work_title: &'a str,
    /// The work's preferred title as stored.
    pub title: &'a str,
    /// The language of `title` as an ISO 639 code.
    pub language: Option<&'a str>,
    pub year: Option<i32>,
    pub volume: Option<u32>,
    pub item_id: Option<&'a ItemId>,
    pub extension: &'a str,
}

/// The forms of a name that the catalogue displays and files under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameForms {
    pub display: String,
    pub sort: String,
}

/// The `[naming]` options that shape a filename.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NamingOptions {
    /// English titles get Chicago title case.
    pub title_case: bool,
    /// The name ends with the item ID in brackets.
    pub item_id: bool,
}

/// Builds the filename within [`MAX_FILENAME_BYTES`]. When the creator and the title do not fit
/// beside the suffix, the creator is cut to the larger of half the room and what the whole
/// title leaves, and the title to the rest.
#[must_use]
pub fn filename(name: &FileName, options: NamingOptions) -> String {
    let english = matches!(name.language, Some("en" | "eng"));
    let title = if options.title_case && english {
        title_case(name.title)
    } else {
        name.title.to_owned()
    };
    let creator = sanitize(name.creator.unwrap_or(name.work_title));
    let title = sanitize(&title);
    let suffix = suffix(name, options);
    let budget = MAX_FILENAME_BYTES.saturating_sub(suffix.len());
    let room = budget.saturating_sub(SEPARATOR.len());
    let creator = truncate(&creator, room.saturating_sub(title.len()).max(room / 2));
    let title = truncate(&title, room.saturating_sub(creator.len()));
    let stem = [creator, title]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(SEPARATOR);
    format!("{stem}{suffix}")
}

/// The standard filename of an item of `edition` of `work`: the creator slot holds `creator`, the
/// sort form of the first author, or else the work's original title or preferred title; the title
/// is the work's preferred title in its language.
#[must_use]
pub fn item_file_name(
    work: &Work,
    edition: &Edition,
    creator: Option<&str>,
    (volume, item_id): (Option<u32>, &ItemId),
    extension: &str,
    options: NamingOptions,
) -> String {
    let name = FileName {
        creator,
        work_title: work
            .original_title
            .as_deref()
            .unwrap_or(&work.preferred_title),
        title: &work.preferred_title,
        language: title::preferred_language(work, edition.language.as_deref()),
        year: edition.year,
        volume,
        item_id: Some(item_id),
        extension,
    };
    filename(&name, options)
}

/// Replaces `:` with ` - `, deletes `" * / < > ? \ |` and control characters, collapses runs
/// of whitespace to one space, and removes leading spaces and trailing spaces and periods.
#[must_use]
pub fn sanitize(text: &str) -> String {
    let replaced: String = text
        .chars()
        .filter(|c| !matches!(c, '"' | '*' | '/' | '<' | '>' | '?' | '\\' | '|') && !c.is_control())
        .map(|c| {
            if c == ':' {
                " - ".to_owned()
            } else {
                c.to_string()
            }
        })
        .collect();
    let collapsed = replaced.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.trim_end_matches([' ', '.']).to_owned()
}

/// Applies Chicago title case: every word is capitalized except articles, coordinating
/// conjunctions, and prepositions of four or fewer letters, which are lowercased unless they
/// start or end the title or follow a colon or an em dash. A word with a capital letter after its first
/// character, such as `iPhone` or `USSR`, is kept as written.
#[must_use]
pub fn title_case(title: &str) -> String {
    let words: Vec<&str> = title.split(' ').collect();
    let last = words.iter().rposition(|word| !word.is_empty());
    let mut starts_phrase = true;
    let mut cased = Vec::with_capacity(words.len());
    for (index, word) in words.iter().enumerate() {
        let edge = starts_phrase || Some(index) == last;
        let segments: Vec<String> = word
            .split(EM_DASH)
            .enumerate()
            .map(|(segment_index, segment)| {
                let starts = edge || segment_index > 0;
                segment
                    .split('-')
                    .enumerate()
                    .map(|(part_index, part)| case_word(part, starts && part_index == 0))
                    .collect::<Vec<_>>()
                    .join("-")
            })
            .collect();
        cased.push(segments.join(&EM_DASH.to_string()));
        if !word.is_empty() {
            starts_phrase = word.ends_with(':') || word.ends_with(EM_DASH);
        }
    }
    cased.join(" ")
}

/// The natural-order and sort forms of a name written as an LC authorized access point, with
/// its fuller forms in parentheses and its dates left out: `Spengler, Oswald, 1880-1936` has the
/// display form `Oswald Spengler` and the sort form `Spengler, Oswald`, and `Snorri Sturluson,
/// 1179?-1241` has `Snorri Sturluson` for both.
#[must_use]
pub fn name_forms(authorized: &str) -> NameForms {
    let mut without_fuller = String::new();
    let mut depth = 0_usize;
    for c in authorized.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => without_fuller.push(c),
            _ => {}
        }
    }
    let mut segments: Vec<String> = without_fuller
        .split(',')
        .map(|segment| segment.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|segment| !segment.is_empty())
        .collect();
    while segments.len() > 1
        && segments
            .last()
            .is_some_and(|segment| segment.chars().any(|c| c.is_ascii_digit()))
    {
        segments.pop();
    }
    let sort = segments.join(", ");
    let display = match segments.as_slice() {
        [surname, given] => format!("{given} {surname}"),
        _ => sort.clone(),
    };
    NameForms { display, sort }
}

/// A name as a source gives it in the inverted form that RDA enters a person under when no
/// authority record exists: the last word first, as in `Spengler, Oswald` for `Oswald
/// Spengler`. A name that has a comma or a single word is kept as written.
#[must_use]
pub fn inverted(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    match words.split_last() {
        Some((surname, given)) if !name.contains(',') && !given.is_empty() => {
            format!("{surname}, {}", given.join(" "))
        }
        _ => words.join(" "),
    }
}

/// The count of characters of the leading article of a title in `language`, with the space
/// after it, that sorting skips: 4 for `The Iliad` in English, 2 for `L'Étranger` in French.
/// A title without a known language, or whose article is the whole title, has none.
#[must_use]
pub fn non_filing(title: &str, language: Option<&str>) -> u32 {
    let Some(articles) = language.and_then(articles_of) else {
        return 0;
    };
    let lower = title.to_lowercase().replace('\u{2019}', "'");
    let skipped = articles.iter().find_map(|article| {
        let rest = lower.strip_prefix(article)?;
        let (space, word) = if article.ends_with('\'') {
            (0, rest)
        } else {
            let space = rest.chars().next().filter(|c| c.is_whitespace())?;
            (1, &rest[space.len_utf8()..])
        };
        word.starts_with(char::is_alphanumeric)
            .then(|| article.chars().count() + space)
    });
    skipped.map_or(0, |count| u32::try_from(count).unwrap_or_default())
}

/// The articles of a language code such as `eng` or `en-GB`, compared without case.
fn articles_of(language: &str) -> Option<&'static [&'static str]> {
    let primary = language
        .split(['-', '_'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    ARTICLES
        .iter()
        .find(|(codes, _)| codes.contains(&primary.as_str()))
        .map(|(_, articles)| *articles)
}

/// The first run of digits in a part designation as a volume number, such as 1 for `v. 1`.
#[must_use]
pub fn volume_number(designation: &str) -> Option<u32> {
    let digits: String = designation
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

/// Derives a six-character item ID from 30 bits of `random`.
#[must_use]
pub fn item_id(random: u128) -> ItemId {
    let id = (0..ITEM_ID_LENGTH)
        .map(|index| {
            let bits = (random >> (5 * index)) & 0b1_1111;
            char::from(ITEM_ID_ALPHABET[usize::try_from(bits).unwrap_or_default()])
        })
        .collect();
    ItemId(id)
}

fn suffix(name: &FileName, options: NamingOptions) -> String {
    let extension = sanitize(name.extension);
    [
        name.year.map(|year| format!(" ({year})")),
        name.volume.map(|volume| format!(" - v. {volume:02}")),
        name.item_id
            .filter(|_| options.item_id)
            .map(|id| format!(" [{}]", id.0)),
        (!extension.is_empty()).then(|| format!(".{extension}")),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Cuts `text` to at most `max` bytes at a character boundary, then removes trailing spaces
/// and periods.
fn truncate(text: &str, max: usize) -> String {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].trim_end_matches([' ', '.']).to_owned()
}

fn case_word(word: &str, edge: bool) -> String {
    let Some(first) = word.find(char::is_alphanumeric) else {
        return word.to_owned();
    };
    let (lead, rest) = word.split_at(first);
    let core: String = rest
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '\'')
        .collect();
    let has_inner_capital = rest.chars().skip(1).any(char::is_uppercase);
    if has_inner_capital {
        return word.to_owned();
    }
    let lower = core.to_lowercase();
    if !edge && MINOR_WORDS.contains(&lower.as_str()) {
        return format!("{lead}{}", rest.to_lowercase());
    }
    let mut chars = rest.chars();
    let capital: String = chars
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .collect();
    format!("{lead}{capital}{}", chars.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPTIONS: NamingOptions = NamingOptions {
        title_case: true,
        item_id: true,
    };

    fn name<'a>(creator: Option<&'a str>, title: &'a str, id: &'a ItemId) -> FileName<'a> {
        FileName {
            creator,
            work_title: "Untergang des Abendlandes",
            title,
            language: Some("eng"),
            year: Some(1926),
            volume: None,
            item_id: Some(id),
            extension: "pdf",
        }
    }

    #[test]
    fn filenames_follow_the_standard() {
        let id = ItemId("k3f9q2".into());
        let spengler = name(Some("Spengler, Oswald"), "The decline of the West", &id);
        let cases = [
            (
                FileName {
                    volume: Some(1),
                    ..spengler.clone()
                },
                OPTIONS,
                "Spengler, Oswald - The Decline of the West (1926) - v. 01 [k3f9q2].pdf",
            ),
            (
                spengler.clone(),
                NamingOptions {
                    title_case: false,
                    item_id: false,
                },
                "Spengler, Oswald - The decline of the West (1926).pdf",
            ),
            (
                FileName {
                    creator: None,
                    work_title: "Edda Snorra Sturlusonar",
                    title: "The prose Edda",
                    year: Some(2005),
                    extension: "epub",
                    ..spengler.clone()
                },
                OPTIONS,
                "Edda Snorra Sturlusonar - The Prose Edda (2005) [k3f9q2].epub",
            ),
            (
                FileName {
                    title: "Der Untergang des Abendlandes",
                    language: Some("ger"),
                    year: None,
                    volume: Some(12),
                    ..spengler.clone()
                },
                OPTIONS,
                "Spengler, Oswald - Der Untergang des Abendlandes - v. 12 [k3f9q2].pdf",
            ),
            (
                FileName {
                    title: "Brat'ia Karamazovy: roman",
                    language: None,
                    item_id: None,
                    ..spengler.clone()
                },
                OPTIONS,
                "Spengler, Oswald - Brat'ia Karamazovy - roman (1926).pdf",
            ),
            (
                FileName {
                    creator: Some("Adams, Jason"),
                    title: "Non-western anarchisms: rethinking the global context?",
                    ..spengler
                },
                OPTIONS,
                "Adams, Jason - Non-Western Anarchisms - Rethinking the Global Context \
                 (1926) [k3f9q2].pdf",
            ),
        ];
        for (name, options, expected) in cases {
            assert_eq!(filename(&name, options), expected);
        }
    }

    #[test]
    fn long_filenames_are_truncated_to_the_byte_limit_at_a_character_boundary() {
        let id = ItemId("x7m2p1".into());
        let long_title = "é".repeat(300);
        let long_creator = "ø".repeat(300);
        let cases = [
            (Some("Spengler, Oswald"), long_title.as_str()),
            (Some(long_creator.as_str()), "Title"),
            (Some(long_creator.as_str()), long_title.as_str()),
        ];
        for (creator, title) in cases {
            let built = filename(
                &FileName {
                    language: None,
                    ..name(creator, title, &id)
                },
                OPTIONS,
            );
            assert!(built.len() <= MAX_FILENAME_BYTES, "{}", built.len());
            assert!(built.len() > MAX_FILENAME_BYTES - 2, "{}", built.len());
            assert!(built.ends_with(" (1926) [x7m2p1].pdf"), "{built}");
        }
    }

    #[test]
    fn sanitize_keeps_only_characters_that_fat_and_exfat_accept() {
        let cases = [
            ("Title: subtitle", "Title - subtitle"),
            ("a\"b*c/d<e>f?g\\h|i", "abcdefghi"),
            ("tab\there\u{0}\u{1f}", "tabhere"),
            ("  spaced   out  ", "spaced out"),
            ("Ends with dots...", "Ends with dots"),
            ("Ends. . .", "Ends"),
            ("Ūnicode ✓ kept", "Ūnicode ✓ kept"),
            ("", ""),
        ];
        for (input, expected) in cases {
            assert_eq!(sanitize(input), expected, "{input:?}");
        }
    }

    #[test]
    fn title_case_follows_chicago() {
        let cases = [
            ("The decline of the West", "The Decline of the West"),
            ("the brothers karamazov", "The Brothers Karamazov"),
            ("a tale of two cities", "A Tale of Two Cities"),
            ("war and peace", "War and Peace"),
            ("what the world is made of", "What the World Is Made Of"),
            (
                "history: a very short introduction",
                "History: A Very Short Introduction",
            ),
            ("the state and revolution", "The State and Revolution"),
            ("travels through america", "Travels Through America"),
            ("writing about the USSR", "Writing About the USSR"),
            ("my iPhone and me", "My iPhone and Me"),
            ("THE DECLINE OF THE WEST", "THE DECLINE OF THE WEST"),
            ("reflections on violence", "Reflections on Violence"),
            ("the Poetic Edda", "The Poetic Edda"),
            (
                "self-reliance and other essays",
                "Self-Reliance and Other Essays",
            ),
            (
                "\"on liberty\" and other writings",
                "\"On Liberty\" and Other Writings",
            ),
            ("(notes) from underground", "(Notes) from Underground"),
            ("l'étranger", "L'étranger"),
            (
                "democracy\u{2014}the god that failed",
                "Democracy\u{2014}The God That Failed",
            ),
            ("war\u{2014} and peace", "War\u{2014} And Peace"),
            ("", ""),
        ];
        for (input, expected) in cases {
            assert_eq!(title_case(input), expected, "{input:?}");
        }
    }

    #[test]
    fn name_forms_drop_dates_and_fuller_forms() {
        let cases = [
            (
                "Spengler, Oswald, 1880-1936",
                "Oswald Spengler",
                "Spengler, Oswald",
            ),
            (
                "Hughes, H. Stuart (Henry Stuart), 1916-1999",
                "H. Stuart Hughes",
                "Hughes, H. Stuart",
            ),
            (
                "Atkinson, Charles Francis, 1880-",
                "Charles Francis Atkinson",
                "Atkinson, Charles Francis",
            ),
            (
                "Snorri Sturluson, 1179?-1241",
                "Snorri Sturluson",
                "Snorri Sturluson",
            ),
            ("Homer", "Homer", "Homer"),
            (
                "Oxford University Press",
                "Oxford University Press",
                "Oxford University Press",
            ),
            ("1984", "1984", "1984"),
            (
                "Gregory, of Nyssa, Saint, approximately 335-approximately 394",
                "Gregory, of Nyssa, Saint",
                "Gregory, of Nyssa, Saint",
            ),
        ];
        for (authorized, display, sort) in cases {
            assert_eq!(
                name_forms(authorized),
                NameForms {
                    display: display.into(),
                    sort: sort.into()
                },
                "{authorized}"
            );
        }
    }

    #[test]
    fn inverted_puts_the_last_word_first_unless_the_name_is_inverted() {
        let cases = [
            ("Oswald Spengler", "Spengler, Oswald"),
            ("H.  Stuart Hughes", "Hughes, H. Stuart"),
            ("Spengler, Oswald", "Spengler, Oswald"),
            ("Homer", "Homer"),
            ("", ""),
        ];
        for (name, expected) in cases {
            assert_eq!(inverted(name), expected, "{name}");
        }
    }

    #[test]
    fn non_filing_counts_the_leading_article_of_the_title_language() {
        let cases = [
            ("The Iliad", Some("eng"), 4),
            ("the iliad", Some("en-GB"), 4),
            ("A Tale of Two Cities", Some("en"), 2),
            ("An Essay on Man", Some("ENG"), 3),
            ("Another Country", Some("eng"), 0),
            ("The", Some("eng"), 0),
            ("The Iliad", None, 0),
            ("The Iliad", Some("lat"), 0),
            ("Der Untergang des Abendlandes", Some("ger"), 4),
            ("Die Welt als Wille", Some("deu"), 4),
            ("Eine kleine Nachtmusik", Some("de"), 5),
            ("'s Heilige Land", Some("ger"), 3),
            ("Le Rouge et le noir", Some("fre"), 3),
            ("L'Étranger", Some("fra"), 2),
            ("L\u{2019}Étranger", Some("fre"), 2),
            ("Les Misérables", Some("fre"), 4),
            ("El ingenioso hidalgo", Some("spa"), 3),
            ("Los de abajo", Some("es"), 4),
            ("Il nome della rosa", Some("ita"), 3),
            ("Gl'innamorati", Some("ita"), 3),
            ("I promessi sposi", Some("it"), 2),
            ("Un'avventura", Some("ita"), 3),
            ("Die Welt", Some("eng"), 0),
            ("L' Étranger", Some("fre"), 0),
        ];
        for (title, language, expected) in cases {
            assert_eq!(
                non_filing(title, language),
                expected,
                "{title} {language:?}"
            );
        }
    }

    #[test]
    fn volume_numbers_are_the_first_digits_of_a_designation() {
        let cases = [
            ("v. 1", Some(1)),
            ("Bd. 12", Some(12)),
            ("v. 2, pt. 3", Some(2)),
            ("no. 007", Some(7)),
            ("supplement", None),
        ];
        for (designation, expected) in cases {
            assert_eq!(volume_number(designation), expected, "{designation}");
        }
    }

    #[test]
    fn item_ids_are_six_characters_of_the_alphabet() {
        let cases = [
            (0, "000000"),
            (u128::MAX, "zzzzzz"),
            (1 | (31 << 25), "10000z"),
            (0b00010_00001 | (1 << 30), "120000"),
        ];
        for (random, expected) in cases {
            assert_eq!(item_id(random), ItemId(expected.into()), "{random:#x}");
        }
    }
}
