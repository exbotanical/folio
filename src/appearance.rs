//! The appearance of the apps: the themes that the built-in theme and the themes folder offer,
//! and the selection of a theme and a mode, which is stored in the state directory and wins over
//! the configured theme. A selected theme that is missing or invalid falls back to the built-in
//! theme.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::core::config::Appearance as AppearanceConfig;
use crate::core::theme::{self, Appearance, Theme, ThemeError};

const THEME_KEY: &str = "theme";
const MODE_KEY: &str = "mode";

/// Whether the apps follow the system's light or dark appearance or use one of them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    System,
    Light,
    Dark,
}

impl Mode {
    fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

/// A theme as Settings lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct ThemeListing {
    pub id: String,
    pub name: String,
    pub appearances: Vec<Appearance>,
    pub valid: bool,
    /// Why the theme is invalid.
    pub error: Option<String>,
    /// The keys of the theme's appearance tables that are ignored.
    pub warnings: Vec<String>,
}

/// The theme and mode in effect, and every theme.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct AppearanceView {
    pub theme: String,
    pub mode: Mode,
    /// The built-in theme first, then the custom themes in order of id.
    pub themes: Vec<ThemeListing>,
}

/// A change of the selection; each value that is present replaces the stored one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SelectionChange {
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default)]
    pub mode: Option<Mode>,
}

/// A failed read or write of the appearance.
#[derive(Debug, thiserror::Error)]
pub enum AppearanceError {
    #[error("reading {path}")]
    Read { path: PathBuf, source: io::Error },

    #[error("writing {path}")]
    Write { path: PathBuf, source: io::Error },

    #[error("no theme has the id {id}")]
    UnknownTheme { id: String },

    #[error("the theme {id} is invalid")]
    InvalidTheme { id: String, source: ThemeError },
}

/// A theme file read from the themes folder, or the built-in theme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offered {
    pub id: String,
    pub theme: Result<Theme, ThemeError>,
}

/// The built-in theme, then each `<id>.toml` of the themes folder in order of id; a missing
/// folder has none.
///
/// # Errors
///
/// Returns [`AppearanceError::Read`] when the folder exists and cannot be listed.
pub fn offered(config: &AppearanceConfig) -> Result<Vec<Offered>, AppearanceError> {
    let mut themes = vec![Offered {
        id: theme::DEFAULT_ID.to_owned(),
        theme: Ok(Theme::builtin()),
    }];
    let entries = match fs::read_dir(&config.themes_dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(themes),
        Err(source) => {
            return Err(AppearanceError::Read {
                path: config.themes_dir.clone(),
                source,
            });
        }
    };
    let mut files: Vec<(String, PathBuf)> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "toml")
        })
        .filter_map(|path| {
            let id = path.file_stem()?.to_str()?.to_owned();
            (id != theme::DEFAULT_ID).then_some((id, path))
        })
        .collect();
    files.sort();
    themes.extend(files.into_iter().map(|(id, path)| Offered {
        theme: read_theme(&id, &path),
        id,
    }));
    Ok(themes)
}

/// The theme and mode in effect with every offered theme. The selection's theme wins over the
/// configured one; a missing or invalid theme falls back to the built-in theme.
///
/// # Errors
///
/// Returns [`AppearanceError::Read`] when the themes folder or the selection cannot be read.
pub fn view(config: &AppearanceConfig) -> Result<AppearanceView, AppearanceError> {
    let offered = offered(config)?;
    let (selected, mode) = selection(&config.selection)?;
    let wanted = selected.unwrap_or_else(|| config.theme.clone());
    let theme = if offered
        .iter()
        .any(|offer| offer.id == wanted && offer.theme.is_ok())
    {
        wanted
    } else {
        theme::DEFAULT_ID.to_owned()
    };
    Ok(AppearanceView {
        theme,
        mode: mode.unwrap_or_default(),
        themes: offered.iter().map(listing).collect(),
    })
}

/// The theme in effect, parsed.
///
/// # Errors
///
/// Returns [`AppearanceError::Read`] when the themes folder or the selection cannot be read.
pub fn current_theme(config: &AppearanceConfig) -> Result<Theme, AppearanceError> {
    let view = view(config)?;
    Ok(offered(config)?
        .into_iter()
        .find(|offer| offer.id == view.theme)
        .and_then(|offer| offer.theme.ok())
        .unwrap_or_else(Theme::builtin))
}

/// Stores the values that `change` gives in the selection file, keeping its other keys, by
/// writing a temporary file beside it and renaming it over the file.
///
/// # Errors
///
/// Returns [`AppearanceError::UnknownTheme`] or [`AppearanceError::InvalidTheme`] for a theme
/// that is not offered or not valid, [`AppearanceError::Read`] when the themes folder or the
/// selection cannot be read, and [`AppearanceError::Write`] when the file cannot be written.
pub fn select(config: &AppearanceConfig, change: &SelectionChange) -> Result<(), AppearanceError> {
    if let Some(id) = &change.theme {
        let offer = offered(config)?
            .into_iter()
            .find(|offer| offer.id == *id)
            .ok_or_else(|| AppearanceError::UnknownTheme { id: id.clone() })?;
        if let Err(source) = offer.theme {
            return Err(AppearanceError::InvalidTheme {
                id: id.clone(),
                source,
            });
        }
    }
    let path = &config.selection;
    let mut table = stored_table(path)?;
    if let Some(id) = &change.theme {
        table.insert(THEME_KEY.to_owned(), toml::Value::String(id.clone()));
    }
    if let Some(mode) = change.mode {
        table.insert(
            MODE_KEY.to_owned(),
            toml::Value::String(mode.as_str().to_owned()),
        );
    }
    write_atomically(path, &toml::to_string(&table).unwrap_or_default())
}

fn listing(offer: &Offered) -> ThemeListing {
    match &offer.theme {
        Ok(theme) => ThemeListing {
            id: offer.id.clone(),
            name: theme.name.clone(),
            appearances: theme.appearances(),
            valid: true,
            error: None,
            warnings: theme.warnings.clone(),
        },
        Err(error) => ThemeListing {
            id: offer.id.clone(),
            name: offer.id.clone(),
            appearances: Vec::new(),
            valid: false,
            error: Some(error.to_string()),
            warnings: Vec::new(),
        },
    }
}

fn read_theme(id: &str, path: &Path) -> Result<Theme, ThemeError> {
    let text = fs::read_to_string(path).map_err(|error| ThemeError::Parse {
        message: error.to_string(),
    })?;
    Theme::parse(id, &text)
}

/// The selection's theme and mode; a missing file, a file that is not TOML, and values of the
/// wrong kind select nothing.
fn selection(path: &Path) -> Result<(Option<String>, Option<Mode>), AppearanceError> {
    let table = stored_table(path)?;
    let theme = table
        .get(THEME_KEY)
        .and_then(toml::Value::as_str)
        .filter(|id| theme::is_id(id))
        .map(str::to_owned);
    let mode = table
        .get(MODE_KEY)
        .and_then(|value| value.clone().try_into::<Mode>().ok());
    Ok((theme, mode))
}

/// The keys of the selection file; an absent file or one that is not TOML has none.
fn stored_table(path: &Path) -> Result<toml::Table, AppearanceError> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text.parse::<toml::Table>().unwrap_or_default()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(toml::Table::new()),
        Err(source) => Err(AppearanceError::Read {
            path: path.to_owned(),
            source,
        }),
    }
}

fn write_atomically(path: &Path, text: &str) -> Result<(), AppearanceError> {
    let error = |source| AppearanceError::Write {
        path: path.to_owned(),
        source,
    };
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(dir).map_err(error)?;
    let mut temporary = tempfile::Builder::new()
        .prefix(".appearance-")
        .tempfile_in(dir)
        .map_err(error)?;
    io::Write::write_all(temporary.as_file_mut(), text.as_bytes()).map_err(error)?;
    temporary.as_file().sync_all().map_err(error)?;
    temporary
        .persist(path)
        .map_err(|persist| error(persist.error))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use super::*;
    use crate::core::theme::REQUIRED_TOKENS;

    fn config(dir: &Path, theme: &str) -> AppearanceConfig {
        AppearanceConfig {
            theme: theme.into(),
            themes_dir: dir.join("themes"),
            selection: dir.join("state/folio/appearance.toml"),
        }
    }

    fn write_theme(dir: &Path, id: &str, name: &str) {
        let mut text = format!("name = \"{name}\"\n[dark]\n");
        for token in REQUIRED_TOKENS {
            let _ = writeln!(text, "{token} = \"#282a36\"");
        }
        fs::create_dir_all(dir.join("themes")).unwrap();
        fs::write(dir.join("themes").join(format!("{id}.toml")), text).unwrap();
    }

    fn summary(view: &AppearanceView) -> (String, Mode, Vec<(String, bool)>) {
        (
            view.theme.clone(),
            view.mode,
            view.themes
                .iter()
                .map(|theme| (theme.id.clone(), theme.valid))
                .collect(),
        )
    }

    #[test]
    fn the_selection_wins_over_the_configured_theme_and_falls_back_to_the_default() {
        let dir = tempfile::tempdir().unwrap();
        let without_folder = view(&config(dir.path(), "dracula")).unwrap();
        write_theme(dir.path(), "dracula", "Dracula");
        write_theme(dir.path(), "nord", "Nord");
        fs::write(dir.path().join("themes/broken.toml"), "name = 1").unwrap();
        fs::write(dir.path().join("themes/notes.txt"), "").unwrap();
        let configured = view(&config(dir.path(), "dracula")).unwrap();
        let selection = dir.path().join("state/folio/appearance.toml");
        fs::create_dir_all(selection.parent().unwrap()).unwrap();
        fs::write(&selection, "theme = \"nord\"\nmode = \"dark\"\nkept = 1\n").unwrap();
        let selected = view(&config(dir.path(), "dracula")).unwrap();
        fs::write(&selection, "theme = \"broken\"\nmode = \"dim\"\n").unwrap();
        let invalid = view(&config(dir.path(), "dracula")).unwrap();
        let themes = |valid: &[(&str, bool)]| -> Vec<(String, bool)> {
            valid
                .iter()
                .map(|(id, ok)| ((*id).to_owned(), *ok))
                .collect()
        };
        let all = themes(&[
            ("default", true),
            ("broken", false),
            ("dracula", true),
            ("nord", true),
        ]);
        assert_eq!(
            [
                summary(&without_folder),
                summary(&configured),
                summary(&selected),
                summary(&invalid)
            ],
            [
                ("default".into(), Mode::System, themes(&[("default", true)])),
                ("dracula".into(), Mode::System, all.clone()),
                ("nord".into(), Mode::Dark, all.clone()),
                ("default".into(), Mode::System, all),
            ]
        );
    }

    #[test]
    fn select_writes_the_given_values_and_keeps_the_other_keys() {
        let dir = tempfile::tempdir().unwrap();
        write_theme(dir.path(), "nord", "Nord");
        fs::write(dir.path().join("themes/broken.toml"), "name = 1").unwrap();
        let config = config(dir.path(), "default");
        select(
            &config,
            &SelectionChange {
                theme: Some("nord".into()),
                mode: None,
            },
        )
        .unwrap();
        let text = fs::read_to_string(&config.selection).unwrap();
        fs::write(&config.selection, format!("{text}hook = \"switcher\"\n")).unwrap();
        select(
            &config,
            &SelectionChange {
                theme: None,
                mode: Some(Mode::Light),
            },
        )
        .unwrap();
        let stored: toml::Table = fs::read_to_string(&config.selection)
            .unwrap()
            .parse()
            .unwrap();
        let refused = [
            select(
                &config,
                &SelectionChange {
                    theme: Some("missing".into()),
                    mode: None,
                },
            ),
            select(
                &config,
                &SelectionChange {
                    theme: Some("broken".into()),
                    mode: None,
                },
            ),
        ];
        assert_eq!(
            (
                stored.get("theme").and_then(toml::Value::as_str),
                stored.get("mode").and_then(toml::Value::as_str),
                stored.get("hook").and_then(toml::Value::as_str),
                matches!(refused[0], Err(AppearanceError::UnknownTheme { .. })),
                matches!(refused[1], Err(AppearanceError::InvalidTheme { .. })),
                current_theme(&config).unwrap().id,
            ),
            (
                Some("nord"),
                Some("light"),
                Some("switcher"),
                true,
                true,
                "nord".to_owned()
            )
        );
    }
}
