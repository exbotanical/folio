//! The apps' themes: the built-in `default` theme and the custom themes, each a TOML file with a
//! display name, a `[light]` and a `[dark]` table of colour tokens of which at least one is
//! present, and an optional `[style]` table of fonts, radii, and label shape; and the CSS custom
//! properties that a theme sets.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// The id of the built-in theme.
pub const DEFAULT_ID: &str = "default";

const DEFAULT_THEME: &str = include_str!("default.toml");

/// The colour tokens that each appearance table of a theme sets.
pub const REQUIRED_TOKENS: [&str; 22] = [
    "bg",
    "surface",
    "surface_2",
    "surface_3",
    "line",
    "line_strong",
    "text",
    "text_2",
    "text_3",
    "accent",
    "accent_text",
    "accent_ink",
    "accent_weak",
    "ok",
    "ok_weak",
    "warn",
    "warn_weak",
    "danger",
    "danger_weak",
    "focus",
    "shadow",
    "control_line",
];

/// The optional colour tokens, each with the required token it takes its value from when a theme
/// does not set it.
pub const DERIVED_TOKENS: [(&str, &str); 6] = [
    ("add_bg", "ok_weak"),
    ("add_ink", "ok"),
    ("del_bg", "danger_weak"),
    ("del_ink", "danger"),
    ("chg_bg", "warn_weak"),
    ("chg_ink", "warn"),
];

/// folio's own colour tokens, the tone of each intake status, each with the required token it
/// takes its value from when a theme does not set it.
pub const APP_TOKENS: [(&str, &str); 5] = [
    ("tone_pending", "text_3"),
    ("tone_identified", "ok"),
    ("tone_review", "warn"),
    ("tone_applied", "accent"),
    ("tone_rejected", "danger"),
];

/// The `[style]` keys.
pub const STYLE_KEYS: [&str; 8] = [
    "font_sans",
    "font_mono",
    "font_display",
    "font_readout",
    "radius_1",
    "radius_2",
    "label_case",
    "label_tracking",
];

const COLOUR_FUNCTIONS: [&str; 5] = ["rgb(", "rgba(", "hsl(", "hsla(", "oklch("];

/// An appearance: light or dark.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ToSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    Light,
    Dark,
}

impl Appearance {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

/// A theme whose file defines one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Theme {
    pub id: String,
    pub name: String,
    /// The colour tokens of each appearance the theme has.
    pub palettes: BTreeMap<Appearance, BTreeMap<String, String>>,
    pub style: BTreeMap<String, String>,
    /// The keys of the appearance tables that are not tokens folio knows, which are ignored.
    pub warnings: Vec<String>,
}

/// A theme file that does not define a theme.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ThemeError {
    #[error("the file name is not a theme id of lowercase letters, digits, - and _")]
    InvalidId,

    #[error(
        "the file is not TOML with a name and only the light, dark, and style tables: {message}"
    )]
    Parse { message: String },

    #[error("the theme has neither a light nor a dark table")]
    NoAppearance,

    #[error("the {appearance} table has no {token}")]
    MissingToken {
        appearance: &'static str,
        token: &'static str,
    },

    #[error("{token} in the {appearance} table is {value:?}, which is not a CSS colour")]
    InvalidColour {
        appearance: &'static str,
        token: String,
        value: String,
    },

    #[error("{key} is not a style key")]
    UnknownStyle { key: String },

    #[error("the style {key} is {value:?}, which is empty or has a character CSS does not allow")]
    InvalidStyle { key: String, value: String },

    #[error("the name is empty")]
    EmptyName,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ThemeFile {
    name: String,
    light: Option<BTreeMap<String, String>>,
    dark: Option<BTreeMap<String, String>>,
    #[serde(default)]
    style: BTreeMap<String, String>,
}

impl Theme {
    /// The built-in theme.
    ///
    /// # Panics
    ///
    /// Panics when the built-in theme file does not define a theme, which the tests rule out.
    #[must_use]
    pub fn builtin() -> Self {
        Self::parse(DEFAULT_ID, DEFAULT_THEME).expect("the built-in theme is valid")
    }

    /// Reads the theme with the id `id` from the text of its file.
    ///
    /// # Errors
    ///
    /// Returns a [`ThemeError`] for an invalid id, a file that is not a theme's TOML, a theme
    /// without an appearance table, a missing required token, an invalid colour, and an unknown
    /// or invalid style.
    pub fn parse(id: &str, text: &str) -> Result<Self, ThemeError> {
        if !is_id(id) {
            return Err(ThemeError::InvalidId);
        }
        let file: ThemeFile = toml::from_str(text).map_err(|error| ThemeError::Parse {
            message: error.message().to_owned(),
        })?;
        if file.name.trim().is_empty() {
            return Err(ThemeError::EmptyName);
        }
        let mut palettes = BTreeMap::new();
        let mut warnings = Vec::new();
        for (appearance, table) in [
            (Appearance::Light, file.light),
            (Appearance::Dark, file.dark),
        ] {
            if let Some(table) = table {
                let (palette, ignored) = palette(appearance, table)?;
                warnings.extend(ignored);
                palettes.insert(appearance, palette);
            }
        }
        if palettes.is_empty() {
            return Err(ThemeError::NoAppearance);
        }
        for (key, value) in &file.style {
            if !STYLE_KEYS.contains(&key.as_str()) {
                return Err(ThemeError::UnknownStyle { key: key.clone() });
            }
            if !is_safe_value(value) {
                return Err(ThemeError::InvalidStyle {
                    key: key.clone(),
                    value: value.clone(),
                });
            }
        }
        Ok(Self {
            id: id.to_owned(),
            name: file.name.trim().to_owned(),
            palettes,
            style: file.style,
            warnings,
        })
    }

    /// The appearances the theme has, light first.
    #[must_use]
    pub fn appearances(&self) -> Vec<Appearance> {
        self.palettes.keys().copied().collect()
    }

    /// The theme as CSS: the `[style]` properties, each falling back to `fallback`'s, on `:root`,
    /// and one block of colour tokens per appearance, whose optional tokens and folio's own
    /// tokens without a value take the value of the token they derive from. A theme with one appearance sets it in both
    /// blocks.
    #[must_use]
    pub fn css(&self, fallback: &Self) -> String {
        let mut css = String::from(":root {\n");
        for key in STYLE_KEYS {
            if let Some(value) = self.style.get(key).or_else(|| fallback.style.get(key)) {
                let _ = writeln!(css, "  --{}: {value};", property(key));
            }
        }
        css.push_str("}\n");
        for appearance in [Appearance::Light, Appearance::Dark] {
            let (own, palette) = match self.palettes.get(&appearance) {
                Some(palette) => (appearance, palette),
                None => match self.palettes.iter().next() {
                    Some((other, palette)) => (*other, palette),
                    None => continue,
                },
            };
            let _ = writeln!(
                css,
                "\n:root[data-appearance='{}'] {{\n  color-scheme: {};",
                appearance.as_str(),
                own.as_str()
            );
            for (token, value) in palette {
                let _ = writeln!(css, "  --{}: {value};", property(token));
            }
            for (token, source) in DERIVED_TOKENS.iter().chain(&APP_TOKENS) {
                if !palette.contains_key(*token) {
                    let _ = writeln!(css, "  --{}: var(--{});", property(token), property(source));
                }
            }
            css.push_str("}\n");
        }
        css
    }
}

/// Whether `id` is a theme id: a lowercase letter or digit, then lowercase letters, digits, `-`,
/// and `_`.
#[must_use]
pub fn is_id(id: &str) -> bool {
    let mut bytes = id.bytes();
    bytes
        .next()
        .is_some_and(|first| first.is_ascii_lowercase() || first.is_ascii_digit())
        && bytes.all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_')
        })
}

/// Whether `value` is a CSS colour: a hex colour of 3, 4, 6, or 8 digits, or an `rgb()`,
/// `rgba()`, `hsl()`, `hsla()`, or `oklch()` function of numbers, percentages, angles, commas,
/// spaces, and `/`.
#[must_use]
pub fn is_colour(value: &str) -> bool {
    let value = value.trim();
    if let Some(digits) = value.strip_prefix('#') {
        return matches!(digits.len(), 3 | 4 | 6 | 8)
            && digits.bytes().all(|byte| byte.is_ascii_hexdigit());
    }
    let lower = value.to_ascii_lowercase();
    COLOUR_FUNCTIONS.iter().any(|function| {
        lower
            .strip_prefix(function)
            .and_then(|rest| rest.strip_suffix(')'))
            .is_some_and(|arguments| {
                arguments.bytes().any(|byte| byte.is_ascii_digit())
                    && arguments.bytes().all(|byte| {
                        byte.is_ascii_digit()
                            || matches!(byte, b'.' | b'%' | b',' | b'/' | b' ' | b'-' | b'+')
                            || matches!(byte, b'd' | b'e' | b'g' | b'r' | b'a' | b't' | b'u' | b'n')
                    })
            })
    })
}

/// The tokens of one appearance table, with the keys that folio does not know; a missing required
/// token or an invalid colour is an error.
fn palette(
    appearance: Appearance,
    table: BTreeMap<String, String>,
) -> Result<(BTreeMap<String, String>, Vec<String>), ThemeError> {
    if let Some(token) = REQUIRED_TOKENS
        .iter()
        .find(|token| !table.contains_key(**token))
    {
        return Err(ThemeError::MissingToken {
            appearance: appearance.as_str(),
            token,
        });
    }
    let mut palette = BTreeMap::new();
    let mut ignored = Vec::new();
    for (token, value) in table {
        if !is_known_token(&token) {
            ignored.push(format!(
                "{token} in the {} table is not a token folio knows and is ignored",
                appearance.as_str()
            ));
            continue;
        }
        if !is_colour(&value) {
            return Err(ThemeError::InvalidColour {
                appearance: appearance.as_str(),
                token,
                value,
            });
        }
        palette.insert(token, value.trim().to_owned());
    }
    Ok((palette, ignored))
}

fn is_known_token(token: &str) -> bool {
    REQUIRED_TOKENS.contains(&token)
        || DERIVED_TOKENS.iter().any(|(derived, _)| *derived == token)
        || APP_TOKENS.iter().any(|(own, _)| *own == token)
}

/// Whether a style value is non-empty and free of the characters that end a declaration or a
/// rule.
fn is_safe_value(value: &str) -> bool {
    !value.trim().is_empty()
        && !value
            .chars()
            .any(|c| matches!(c, ';' | '{' | '}' | '<' | '>' | '\\') || c.is_control())
}

/// The CSS custom property name of a key: `surface_2` is `surface-2`.
fn property(key: &str) -> String {
    key.replace('_', "-")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A theme's id, the text of its file, and the appearances it has or why it is invalid.
    type Case = (&'static str, String, Result<Vec<Appearance>, ThemeError>);

    /// A theme file with every required token in the tables it names, and `extra` after them.
    fn theme_file(tables: &[&str], extra: &str) -> String {
        let mut text = String::from("name = \"Test\"\n");
        for table in tables {
            let _ = writeln!(text, "[{table}]");
            for token in REQUIRED_TOKENS {
                let _ = writeln!(text, "{token} = \"#102030\"");
            }
        }
        text.push_str(extra);
        text
    }

    #[test]
    fn the_builtin_theme_has_both_appearances_and_every_token() {
        let theme = Theme::builtin();
        let count = REQUIRED_TOKENS.len() + DERIVED_TOKENS.len() + APP_TOKENS.len();
        assert_eq!(
            (
                theme.appearances(),
                theme
                    .palettes
                    .values()
                    .map(BTreeMap::len)
                    .collect::<Vec<_>>(),
                theme.style.len(),
                theme.warnings.len(),
            ),
            (
                vec![Appearance::Light, Appearance::Dark],
                vec![count, count],
                STYLE_KEYS.len(),
                0
            )
        );
    }

    #[test]
    fn theme_files_are_checked() {
        let cases: Vec<Case> = vec![
            (
                "dracula",
                theme_file(&["light", "dark"], ""),
                Ok(vec![Appearance::Light, Appearance::Dark]),
            ),
            (
                "night_1",
                theme_file(&["dark"], ""),
                Ok(vec![Appearance::Dark]),
            ),
            (
                "styled",
                theme_file(
                    &["light"],
                    "[style]\nradius_1 = \"0\"\nlabel_case = \"uppercase\"\n",
                ),
                Ok(vec![Appearance::Light]),
            ),
            (
                "Bad",
                theme_file(&["light"], ""),
                Err(ThemeError::InvalidId),
            ),
            ("-x", theme_file(&["light"], ""), Err(ThemeError::InvalidId)),
            (
                "empty",
                "name = \"Empty\"\n".to_owned(),
                Err(ThemeError::NoAppearance),
            ),
            (
                "missing",
                theme_file(&["light"], "").replace("control_line = \"#102030\"\n", ""),
                Err(ThemeError::MissingToken {
                    appearance: "light",
                    token: "control_line",
                }),
            ),
            (
                "colour",
                theme_file(&["light"], "").replace("bg = \"#102030\"", "bg = \"red; color: x\""),
                Err(ThemeError::InvalidColour {
                    appearance: "light",
                    token: "bg".into(),
                    value: "red; color: x".into(),
                }),
            ),
            (
                "style",
                theme_file(&["light"], "[style]\nfont_serif = \"Georgia\"\n"),
                Err(ThemeError::UnknownStyle {
                    key: "font_serif".into(),
                }),
            ),
            (
                "unsafe",
                theme_file(
                    &["light"],
                    "[style]\nfont_sans = \"x} body { color: red\"\n",
                ),
                Err(ThemeError::InvalidStyle {
                    key: "font_sans".into(),
                    value: "x} body { color: red".into(),
                }),
            ),
            (
                "nameless",
                theme_file(&["light"], "").replace("Test", " "),
                Err(ThemeError::EmptyName),
            ),
        ];
        for (id, text, expected) in cases {
            assert_eq!(
                Theme::parse(id, &text).map(|theme| theme.appearances()),
                expected,
                "{id}"
            );
        }
        let unknown_top = theme_file(&["light"], "[extra]\nx = \"1\"\n");
        let author = format!("author = \"A\"\n{}", theme_file(&["light"], ""));
        for text in [unknown_top, author] {
            assert!(matches!(
                Theme::parse("unknown", &text),
                Err(ThemeError::Parse { .. })
            ));
        }
    }

    #[test]
    fn unknown_tokens_are_warnings_and_are_left_out() {
        let text =
            theme_file(&["light"], "").replace("[light]\n", "[light]\nbadge_bg = \"#000\"\n");
        let theme = Theme::parse("family", &text).unwrap();
        assert_eq!(
            (
                theme.warnings.len(),
                theme.palettes[&Appearance::Light].contains_key("badge_bg")
            ),
            (1, false)
        );
    }

    #[test]
    fn colours_are_hex_or_colour_functions() {
        let cases = [
            ("#fff", true),
            ("#ffffff80", true),
            ("#ggg", false),
            ("#12345", false),
            ("rgb(40, 42, 54)", true),
            ("rgba(0 0 0 / 0.5)", true),
            ("hsl(231deg 15% 18%)", true),
            ("oklch(0.5 0.09 195)", true),
            ("OKLCH(0.5 0.09 195 / 50%)", true),
            ("oklch()", false),
            ("oklch(0.5 0.09 195", false),
            ("url(x)", false),
            ("red", false),
            ("oklch(0.5 0.09 195); }", false),
        ];
        for (value, expected) in cases {
            assert_eq!(is_colour(value), expected, "{value}");
        }
    }

    #[test]
    fn css_sets_the_style_and_each_appearance() {
        let dark_only = Theme::parse(
            "night",
            &theme_file(
                &["dark"],
                "add_bg = \"#010101\"\n[style]\nradius_1 = \"0\"\n",
            ),
        )
        .unwrap();
        let css = dark_only.css(&Theme::builtin());
        let light = css
            .split(":root[data-appearance='light']")
            .nth(1)
            .unwrap()
            .split(":root[data-appearance='dark']")
            .next()
            .unwrap();
        assert_eq!(
            (
                css.contains("  --radius-1: 0;\n"),
                css.contains("  --radius-2: 12px;\n"),
                light.contains("color-scheme: dark;"),
                light.contains("  --surface-2: #102030;\n"),
                light.contains("  --add-bg: #010101;\n"),
                light.contains("  --add-ink: var(--ok);\n"),
                light.contains("  --tone-applied: var(--accent);\n"),
                css.matches("--bg: #102030;").count(),
            ),
            (true, true, true, true, true, true, true, 2)
        );
    }
}
