//! The catalogue's title standard. A source's title is normalised: LC's transcription of a dash,
//! `--`, becomes an em dash; ISBD punctuation at the end (` /`, ` :`, ` ;`, ` =`, ` ,`, a final
//! period) is removed; the part after ` : ` is the subtitle; and English titles and subtitles
//! get Chicago title case, while titles in other languages keep the source's case. A work's
//! preferred title is its English title where one is known, and its original title beside it is
//! the title in its original language.

use crate::core::model::work::{Work, WorkTitle};
use crate::core::naming::title_case;

const EM_DASH: char = '\u{2014}';
/// The ISBD punctuation that precedes the next area or element, which ends a transcribed title
/// after a space.
const TRAILING_PUNCTUATION: [char; 5] = ['/', ':', ';', '=', ','];
const SUBTITLE_SEPARATOR: &str = " : ";

/// Languages by their ISO 639-1 code and their ISO 639-2 bibliographic and terminology codes,
/// which sources use interchangeably.
const LANGUAGE_CODES: [&[&str]; 24] = [
    &["en", "eng"],
    &["de", "ger", "deu"],
    &["fr", "fre", "fra"],
    &["es", "spa"],
    &["it", "ita"],
    &["pt", "por"],
    &["nl", "dut", "nld"],
    &["ru", "rus"],
    &["pl", "pol"],
    &["cs", "cze", "ces"],
    &["la", "lat"],
    &["el", "gre", "ell"],
    &["sv", "swe"],
    &["da", "dan"],
    &["no", "nor"],
    &["is", "ice", "isl"],
    &["fi", "fin"],
    &["hu", "hun"],
    &["ja", "jpn"],
    &["zh", "chi", "zho"],
    &["ar", "ara"],
    &["he", "heb"],
    &["ro", "rum", "ron"],
    &["tr", "tur"],
];

/// A title proper and its subtitle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleParts {
    pub title: String,
    pub subtitle: Option<String>,
}

/// The title of one edition, as the title rules read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditionTitle<'a> {
    pub title: &'a str,
    pub language: Option<&'a str>,
    pub is_translation: bool,
}

/// What the sources and the catalogue state about a work's titles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TitleSources<'a> {
    /// The title in the original language, such as LC's uniform title.
    pub original_title: Option<&'a str>,
    pub original_language: Option<&'a str>,
    /// Variant and translated titles with their languages.
    pub variants: &'a [WorkTitle],
    /// The editions, each title already normalised.
    pub editions: &'a [EditionTitle<'a>],
}

/// A work's preferred and original titles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Titles {
    pub preferred: String,
    pub original: Option<String>,
}

/// Normalises a title and its subtitle as a source gives them, in `language`.
#[must_use]
pub fn normalize(title: &str, subtitle: Option<&str>, language: Option<&str>) -> TitleParts {
    let title = transcribed(title);
    let (title, split) = match title.split_once(SUBTITLE_SEPARATOR) {
        Some((main, rest)) => (transcribed(main), Some(transcribed(rest))),
        None => (title, None),
    };
    let given = subtitle.map(transcribed).filter(|text| !text.is_empty());
    let subtitle = match (split.filter(|text| !text.is_empty()), given) {
        (Some(split), Some(given)) => Some(format!("{split}: {given}")),
        (split, given) => split.or(given),
    };
    let cased = |text: String| {
        if is_english(language) {
            title_case(&text)
        } else {
            text
        }
    };
    TitleParts {
        title: cased(title),
        subtitle: subtitle.map(cased),
    }
}

/// The preferred title: the title proper of the first English edition, else an English variant
/// title, else the original title, else the first edition's title. The original title: the one
/// the sources give, else the title of the first edition in the original language, else the
/// title of the first edition that is not a translation. `None` without any title.
#[must_use]
pub fn resolve(sources: &TitleSources) -> Option<Titles> {
    let original = original_title(sources);
    let english_edition = sources
        .editions
        .iter()
        .find(|edition| is_english(edition.language))
        .map(|edition| edition.title.to_owned());
    let english_variant = || {
        sources
            .variants
            .iter()
            .find(|variant| is_english(variant.language.as_deref()))
            .map(|variant| normalize(&variant.title, None, Some("eng")).title)
    };
    let first_edition = || {
        sources
            .editions
            .first()
            .map(|edition| edition.title.to_owned())
    };
    let preferred = english_edition
        .or_else(english_variant)
        .or_else(|| original.clone())
        .or_else(first_edition)?;
    Some(Titles {
        preferred,
        original,
    })
}

/// Whether an edition is a translation: its language differs from the work's original language,
/// or it names a translator.
#[must_use]
pub fn is_translation(
    language: Option<&str>,
    original_language: Option<&str>,
    has_translator: bool,
) -> bool {
    let differs = match (language, original_language) {
        (Some(language), Some(original)) => !same_language(language, original),
        _ => false,
    };
    has_translator || differs
}

/// The language of a work's preferred title: English when it differs from the original title,
/// which the title rules choose only for an English title, else the original language, else
/// `edition_language`.
#[must_use]
pub fn preferred_language<'a>(
    work: &'a Work,
    edition_language: Option<&'a str>,
) -> Option<&'a str> {
    if work
        .original_title
        .as_ref()
        .is_some_and(|original| *original != work.preferred_title)
    {
        return Some("eng");
    }
    work.original_language.as_deref().or(edition_language)
}

/// Whether a language code, such as `eng`, `en`, or `en-GB`, is English.
#[must_use]
pub fn is_english(language: Option<&str>) -> bool {
    language.is_some_and(|language| same_language(language, "eng"))
}

/// Whether two language codes name the same language, across ISO 639-1 and 639-2 codes and
/// region subtags, compared without case.
#[must_use]
pub fn same_language(a: &str, b: &str) -> bool {
    let primary = |code: &str| {
        code.split(['-', '_'])
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
    };
    let (a, b) = (primary(a), primary(b));
    a == b
        || LANGUAGE_CODES
            .iter()
            .any(|codes| codes.contains(&a.as_str()) && codes.contains(&b.as_str()))
}

fn original_title(sources: &TitleSources) -> Option<String> {
    let given = sources
        .original_title
        .map(|title| normalize(title, None, sources.original_language).title)
        .filter(|title| !title.is_empty());
    let in_original_language = || {
        let original = sources.original_language?;
        sources
            .editions
            .iter()
            .find(|edition| {
                edition
                    .language
                    .is_some_and(|code| same_language(code, original))
            })
            .map(|edition| edition.title.to_owned())
    };
    let untranslated = || {
        sources
            .editions
            .iter()
            .find(|edition| !edition.is_translation)
            .map(|edition| edition.title.to_owned())
    };
    given.or_else(in_original_language).or_else(untranslated)
}

/// A transcribed title with LC's dashes as em dashes, its whitespace collapsed, and its trailing
/// ISBD punctuation removed.
fn transcribed(text: &str) -> String {
    let dashed = text
        .split("--")
        .map(str::trim)
        .collect::<Vec<_>>()
        .join(&EM_DASH.to_string());
    let mut title = dashed.split_whitespace().collect::<Vec<_>>().join(" ");
    loop {
        let before = title.len();
        if let Some(rest) = title.strip_suffix(TRAILING_PUNCTUATION)
            && (rest.is_empty() || rest.ends_with(' '))
        {
            title = rest.trim_end().to_owned();
        }
        if title.ends_with('.') && !title.ends_with("..") {
            title.pop();
            title = title.trim_end().to_owned();
        }
        if title.len() == before {
            return title;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(title: &str, subtitle: Option<&str>) -> TitleParts {
        TitleParts {
            title: title.into(),
            subtitle: subtitle.map(Into::into),
        }
    }

    fn variant(title: &str, language: Option<&str>) -> WorkTitle {
        WorkTitle {
            title: title.into(),
            language: language.map(Into::into),
        }
    }

    fn edition<'a>(
        title: &'a str,
        language: Option<&'a str>,
        translated: bool,
    ) -> EditionTitle<'a> {
        EditionTitle {
            title,
            language,
            is_translation: translated,
        }
    }

    #[test]
    fn normalize_follows_the_title_standard() {
        let cases = [
            (
                (
                    "Democracy--the god that failed :",
                    Some("the economics and politics of monarchy, democracy, and natural order /"),
                    Some("eng"),
                ),
                parts(
                    "Democracy\u{2014}The God That Failed",
                    Some("The Economics and Politics of Monarchy, Democracy, and Natural Order"),
                ),
            ),
            (
                ("The decline of the West.", None, Some("eng")),
                parts("The Decline of the West", None),
            ),
            (
                (
                    "Revolt against the modern world : politics, religion, and social order in the Kali Yuga",
                    None,
                    Some("en"),
                ),
                parts(
                    "Revolt Against the Modern World",
                    Some("Politics, Religion, and Social Order in the Kali Yuga"),
                ),
            ),
            (
                (
                    "Der Untergang des Abendlandes : Umrisse einer Morphologie der Weltgeschichte",
                    None,
                    Some("ger"),
                ),
                parts(
                    "Der Untergang des Abendlandes",
                    Some("Umrisse einer Morphologie der Weltgeschichte"),
                ),
            ),
            (
                (
                    "Capital : a critique of political economy ;",
                    Some("volume one"),
                    Some("eng"),
                ),
                parts(
                    "Capital",
                    Some("A Critique of Political Economy: Volume One"),
                ),
            ),
            (
                ("Brat'ia Karamazovy -- roman", None, None),
                parts("Brat'ia Karamazovy\u{2014}roman", None),
            ),
            (
                ("Ends with an ellipsis...", None, None),
                parts("Ends with an ellipsis...", None),
            ),
            (("  ", Some(" / "), Some("eng")), parts("", None)),
        ];
        for ((title, subtitle, language), expected) in cases {
            assert_eq!(normalize(title, subtitle, language), expected, "{title:?}");
        }
    }

    #[test]
    fn resolve_prefers_an_english_title_and_keeps_the_original() {
        let english = [edition("The Decline of the West", Some("eng"), true)];
        let german = [edition("Der Untergang des Abendlandes", Some("ger"), false)];
        let hoppe = [edition(
            "Democracy\u{2014}The God That Failed",
            Some("eng"),
            false,
        )];
        let variants = [
            variant("Le déclin", Some("fre")),
            variant("decline of the West", Some("eng")),
        ];
        let cases = [
            (
                TitleSources {
                    original_title: Some("Untergang des Abendlandes"),
                    original_language: Some("ger"),
                    variants: &[],
                    editions: &english,
                },
                Some(("The Decline of the West", Some("Untergang des Abendlandes"))),
            ),
            (
                TitleSources {
                    original_title: None,
                    original_language: Some("ger"),
                    variants: &variants,
                    editions: &german,
                },
                Some(("Decline of the West", Some("Der Untergang des Abendlandes"))),
            ),
            (
                TitleSources {
                    original_title: None,
                    original_language: None,
                    variants: &[],
                    editions: &german,
                },
                Some((
                    "Der Untergang des Abendlandes",
                    Some("Der Untergang des Abendlandes"),
                )),
            ),
            (
                TitleSources {
                    original_title: None,
                    original_language: None,
                    variants: &[],
                    editions: &hoppe,
                },
                Some((
                    "Democracy\u{2014}The God That Failed",
                    Some("Democracy\u{2014}The God That Failed"),
                )),
            ),
            (
                TitleSources {
                    original_title: Some("Ilias"),
                    original_language: Some("grc"),
                    variants: &[],
                    editions: &[],
                },
                Some(("Ilias", Some("Ilias"))),
            ),
            (
                TitleSources {
                    original_title: None,
                    original_language: None,
                    variants: &[],
                    editions: &[],
                },
                None,
            ),
        ];
        for (sources, expected) in cases {
            let resolved = resolve(&sources);
            assert_eq!(
                resolved
                    .as_ref()
                    .map(|titles| (titles.preferred.as_str(), titles.original.as_deref())),
                expected,
                "{sources:?}"
            );
        }
    }

    #[test]
    fn an_edition_is_a_translation_in_another_language_or_with_a_translator() {
        let cases = [
            (Some("eng"), Some("ger"), false, true),
            (Some("en"), Some("eng"), false, false),
            (Some("de"), Some("ger"), false, false),
            (Some("en-GB"), Some("eng"), false, false),
            (Some("eng"), None, true, true),
            (None, Some("ger"), false, false),
            (Some("grc"), Some("GRC"), false, false),
        ];
        for (language, original, translator, expected) in cases {
            assert_eq!(
                is_translation(language, original, translator),
                expected,
                "{language:?} {original:?} {translator}"
            );
        }
    }
}
