//! The configuration file, `folio/config.toml` in the configuration directory, and its
//! defaults.

pub mod defaults;

use std::fs;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::core::fields::{DefinitionError, FieldDefinitions, FieldEntry};
use crate::core::genre::{Forms, FormsEntry, GenreError, Genres, GenresEntry};
use crate::core::naming::NamingOptions;
use crate::core::paths::Dirs;
use crate::core::pattern::PathPattern;
use crate::core::theme;

const DEFAULT_UI_PORT: u16 = 8350;
const DEFAULT_CAPTURE_PORT: u16 = 8351;
const DEFAULT_ROOT: &str = "folio/books";
const DEFAULT_CAPTURES: &str = "folio/captures";
const DEFAULT_COVERS: &str = "folio/covers";
const DEFAULT_THEMES: &str = "folio/themes";
const SELECTION_FILE: &str = "folio/appearance.toml";
const DATABASE_NAME: &str = "catalog.db";
const DEFAULT_INBOX: &str = "~/Downloads";
/// The time a file's size and modification time stay unchanged before an inbox scan records it:
/// longer than a download client leaves a file untouched between two writes.
const DEFAULT_SETTLE_SECONDS: u64 = 30;
/// The score at or above which `folio import --apply` files the top candidate: a matching ISBN
/// and a matching title reach it, and title, creators, and year without an ISBN do not.
const DEFAULT_APPLY_THRESHOLD: f64 = 0.7;
/// The age in days above which the `ClamAV` signatures are reported as old.
const DEFAULT_SIGNATURE_MAX_AGE_DAYS: u32 = 3;
/// The clamdscan processes that scan at once; at most clamd's `MaxThreads`.
const DEFAULT_PARALLEL_SCANS: u32 = 8;

/// The resolved configuration, with every path absolute.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub archive: Archive,
    pub intake: Intake,
    pub server: Server,
    pub sources: Sources,
    pub checks: Checks,
    pub naming: NamingOptions,
    pub appearance: Appearance,
    pub fields: FieldDefinitions,
    pub genres: Genres,
    pub forms: Forms,
}

/// Where the themes and the appearance selection are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Appearance {
    /// The theme used when no selection names one.
    pub theme: String,
    /// The folder of the custom themes, one `<id>.toml` each.
    pub themes_dir: PathBuf,
    /// The file that the selection of a theme and a mode is stored in, under the state
    /// directory.
    pub selection: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Archive {
    /// The flat folder that holds every file item.
    pub root: PathBuf,
    pub database: PathBuf,
    /// The folder that keeps the cover images fetched from Open Library.
    pub covers: PathBuf,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Intake {
    /// The patterns of the folders and files that an inbox scan reads.
    pub inbox: Vec<PathPattern>,
    /// The patterns of the folders that an inbox scan records as audiobooks.
    pub audiobooks: Vec<PathPattern>,
    /// The patterns of the folders and files that an inbox scan never records or descends into.
    pub ignore: Vec<PathPattern>,
    /// How long a file's size and modification time stay unchanged before a scan records it.
    pub settle: Duration,
    /// The folder that stores the photos of captures.
    pub captures: PathBuf,
    /// The score, from 0 to 1, at or above which an import applies its top candidate.
    pub apply_threshold: f64,
    /// Whether `folio serve` scans the inbox patterns and identifies their new files itself.
    pub watch: bool,
    /// Whether an identification files an entry that reaches the apply threshold.
    pub auto_apply: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    /// The listener of the manager app, the API, OPDS, and `KOReader` sync.
    pub ui: SocketAddr,
    /// The listener that a TLS reverse proxy forwards the phone capture app to.
    pub capture: SocketAddr,
    /// The host names, beside the loopback names and the listeners' own addresses, that the
    /// `Host` header of a request may carry, such as the address a reverse proxy serves under.
    pub hosts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sources {
    /// The email address that the Open Library and Wikidata user-agent policies ask for.
    pub user_agent_contact: Option<String>,
    pub openlibrary: Source,
    pub loc: Source,
    pub locnames: Source,
    pub wikidata: Source,
}

/// The checks that every inbox file and capture photo passes before it is identified.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Checks {
    pub malware: Malware,
}

/// The malware check, which scans with `ClamAV`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Malware {
    /// Whether files are scanned; without the scan, the intake queue reports the check skipped.
    pub enabled: bool,
    /// The age in days above which the signatures are reported as old.
    pub signature_max_age_days: u32,
    /// The clamdscan processes that scan at once, at least 1; clamscan always scans alone.
    pub parallel_scans: u32,
}

/// The options of one metadata source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Source {
    pub enabled: bool,
}

impl Default for Source {
    fn default() -> Self {
        Self { enabled: true }
    }
}

/// A configuration file that cannot be read or does not define a configuration.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("reading {path}")]
    Read { path: PathBuf, source: io::Error },

    #[error("parsing {path}")]
    Parse {
        path: PathBuf,
        source: toml::de::Error,
    },

    #[error("{key} is the relative path {path}; paths must be absolute or start with ~/")]
    RelativePath { key: &'static str, path: PathBuf },

    #[error("{key} has the pattern {pattern}, which does not compile")]
    Pattern {
        key: &'static str,
        pattern: String,
        source: globset::Error,
    },

    #[error("intake.apply_threshold is {value}; it must be between 0 and 1")]
    Threshold { value: f64 },

    #[error("checks.malware.parallel_scans is 0; it must be at least 1")]
    ParallelScans,

    #[error(
        "appearance.theme is {id:?}, which is not a theme id of lowercase letters, digits, - and _"
    )]
    ThemeId { id: String },

    #[error("the path {path} is not valid UTF-8")]
    NonUtf8Path { path: PathBuf },

    #[error("in [[fields]]")]
    Fields(#[from] DefinitionError),

    #[error("in [genres] or [forms]")]
    Genres(#[from] GenreError),

    #[error("serializing the configuration")]
    Serialize(#[from] toml::ser::Error),
}

impl Config {
    /// Reads and resolves the configuration file at `path`.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::Read`] when the file cannot be read, [`ConfigError::Parse`] when it
    /// is not a configuration file, and the other variants when a value is invalid.
    pub fn load(path: &Path, dirs: &Dirs) -> Result<Self, ConfigError> {
        let text = fs::read_to_string(path).map_err(|source| ConfigError::Read {
            path: path.to_owned(),
            source,
        })?;
        let file = toml::from_str(&text).map_err(|source| ConfigError::Parse {
            path: path.to_owned(),
            source,
        })?;
        resolve(file, dirs)
    }

    /// The text of a configuration file that sets every key to its default.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::NonUtf8Path`] when a default path is not UTF-8.
    pub fn default_file(dirs: &Dirs) -> Result<String, ConfigError> {
        let file = resolve(ConfigFile::default(), dirs)?.to_file()?;
        Ok(toml::to_string_pretty(&file)?)
    }

    fn to_file(&self) -> Result<ConfigFile, ConfigError> {
        Ok(ConfigFile {
            archive: ArchiveFile {
                root: Some(path_text(&self.archive.root)?),
                database: Some(path_text(&self.archive.database)?),
                covers: Some(path_text(&self.archive.covers)?),
            },
            intake: IntakeFile {
                inbox: Some(pattern_texts(&self.intake.inbox)),
                audiobooks: pattern_texts(&self.intake.audiobooks),
                ignore: pattern_texts(&self.intake.ignore),
                settle_seconds: Some(self.intake.settle.as_secs()),
                captures: Some(path_text(&self.intake.captures)?),
                apply_threshold: Some(self.intake.apply_threshold),
                watch: Some(self.intake.watch),
                auto_apply: Some(self.intake.auto_apply),
            },
            server: ServerFile {
                ui: Some(self.server.ui),
                capture: Some(self.server.capture),
                hosts: self.server.hosts.clone(),
            },
            sources: SourcesFile {
                user_agent_contact: self.sources.user_agent_contact.clone(),
                openlibrary: self.sources.openlibrary,
                loc: self.sources.loc,
                locnames: self.sources.locnames,
                wikidata: self.sources.wikidata,
            },
            checks: ChecksFile {
                malware: MalwareFile {
                    enabled: Some(self.checks.malware.enabled),
                    signature_max_age_days: Some(self.checks.malware.signature_max_age_days),
                    parallel_scans: Some(self.checks.malware.parallel_scans),
                },
            },
            naming: NamingFile {
                title_case: Some(self.naming.title_case),
                item_id: Some(self.naming.item_id),
            },
            appearance: AppearanceFile {
                theme: Some(self.appearance.theme.clone()),
                themes_dir: Some(path_text(&self.appearance.themes_dir)?),
            },
            fields: Some(self.fields.to_entries()),
            genres: Some(self.genres.to_entry()),
            forms: Some(self.forms.to_entry()),
        })
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct ConfigFile {
    archive: ArchiveFile,
    intake: IntakeFile,
    server: ServerFile,
    sources: SourcesFile,
    checks: ChecksFile,
    naming: NamingFile,
    appearance: AppearanceFile,
    #[serde(skip_serializing_if = "Option::is_none")]
    fields: Option<Vec<FieldEntry>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    genres: Option<GenresEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    forms: Option<FormsEntry>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct ArchiveFile {
    #[serde(skip_serializing_if = "Option::is_none")]
    root: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    database: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    covers: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct IntakeFile {
    #[serde(skip_serializing_if = "Option::is_none")]
    inbox: Option<Vec<String>>,
    audiobooks: Vec<String>,
    ignore: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    settle_seconds: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    captures: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    apply_threshold: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    watch: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    auto_apply: Option<bool>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct ServerFile {
    #[serde(skip_serializing_if = "Option::is_none")]
    ui: Option<SocketAddr>,
    #[serde(skip_serializing_if = "Option::is_none")]
    capture: Option<SocketAddr>,
    hosts: Vec<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct SourcesFile {
    #[serde(skip_serializing_if = "Option::is_none")]
    user_agent_contact: Option<String>,
    openlibrary: Source,
    loc: Source,
    locnames: Source,
    wikidata: Source,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct ChecksFile {
    malware: MalwareFile,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct MalwareFile {
    #[serde(skip_serializing_if = "Option::is_none")]
    enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    signature_max_age_days: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    parallel_scans: Option<u32>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct NamingFile {
    #[serde(skip_serializing_if = "Option::is_none")]
    title_case: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    item_id: Option<bool>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct AppearanceFile {
    #[serde(skip_serializing_if = "Option::is_none")]
    theme: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    themes_dir: Option<String>,
}

fn resolve(file: ConfigFile, dirs: &Dirs) -> Result<Config, ConfigError> {
    let root = match file.archive.root {
        Some(root) => absolute("archive.root", dirs, &root)?,
        None => dirs.data.join(DEFAULT_ROOT),
    };
    let database = match file.archive.database {
        Some(database) => absolute("archive.database", dirs, &database)?,
        None => root.join(DATABASE_NAME),
    };
    let covers = match file.archive.covers {
        Some(covers) => absolute("archive.covers", dirs, &covers)?,
        None => dirs.data.join(DEFAULT_COVERS),
    };
    let captures = match file.intake.captures {
        Some(captures) => absolute("intake.captures", dirs, &captures)?,
        None => dirs.data.join(DEFAULT_CAPTURES),
    };
    let inbox = file
        .intake
        .inbox
        .unwrap_or_else(|| vec![DEFAULT_INBOX.to_owned()]);
    let inbox = patterns("intake.inbox", dirs, &inbox)?;
    let audiobooks = patterns("intake.audiobooks", dirs, &file.intake.audiobooks)?;
    let ignore = patterns("intake.ignore", dirs, &file.intake.ignore)?;
    let apply_threshold = file
        .intake
        .apply_threshold
        .unwrap_or(DEFAULT_APPLY_THRESHOLD);
    if !(0.0..=1.0).contains(&apply_threshold) {
        return Err(ConfigError::Threshold {
            value: apply_threshold,
        });
    }
    let parallel_scans = file
        .checks
        .malware
        .parallel_scans
        .unwrap_or(DEFAULT_PARALLEL_SCANS);
    if parallel_scans == 0 {
        return Err(ConfigError::ParallelScans);
    }
    let appearance = resolve_appearance(file.appearance, dirs)?;
    let loopback = |port| SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    Ok(Config {
        archive: Archive {
            root,
            database,
            covers,
        },
        intake: Intake {
            inbox,
            audiobooks,
            ignore,
            settle: Duration::from_secs(
                file.intake.settle_seconds.unwrap_or(DEFAULT_SETTLE_SECONDS),
            ),
            captures,
            apply_threshold,
            watch: file.intake.watch.unwrap_or(true),
            auto_apply: file.intake.auto_apply.unwrap_or(true),
        },
        server: Server {
            ui: file.server.ui.unwrap_or(loopback(DEFAULT_UI_PORT)),
            capture: file
                .server
                .capture
                .unwrap_or(loopback(DEFAULT_CAPTURE_PORT)),
            hosts: file.server.hosts,
        },
        sources: Sources {
            user_agent_contact: file.sources.user_agent_contact,
            openlibrary: file.sources.openlibrary,
            loc: file.sources.loc,
            locnames: file.sources.locnames,
            wikidata: file.sources.wikidata,
        },
        checks: Checks {
            malware: Malware {
                enabled: file.checks.malware.enabled.unwrap_or(true),
                signature_max_age_days: file
                    .checks
                    .malware
                    .signature_max_age_days
                    .unwrap_or(DEFAULT_SIGNATURE_MAX_AGE_DAYS),
                parallel_scans,
            },
        },
        naming: NamingOptions {
            title_case: file.naming.title_case.unwrap_or(true),
            item_id: file.naming.item_id.unwrap_or(true),
        },
        appearance,
        fields: FieldDefinitions::from_entries(file.fields.unwrap_or_else(defaults::fields))?,
        genres: Genres::from_entry(file.genres.unwrap_or_else(defaults::genres))?,
        forms: Forms::from_entry(file.forms.unwrap_or_else(defaults::forms))?,
    })
}

fn resolve_appearance(file: AppearanceFile, dirs: &Dirs) -> Result<Appearance, ConfigError> {
    let themes_dir = match file.themes_dir {
        Some(themes_dir) => absolute("appearance.themes_dir", dirs, &themes_dir)?,
        None => dirs.config.join(DEFAULT_THEMES),
    };
    let theme = file.theme.unwrap_or_else(|| theme::DEFAULT_ID.to_owned());
    if !theme::is_id(&theme) {
        return Err(ConfigError::ThemeId { id: theme });
    }
    Ok(Appearance {
        theme,
        themes_dir,
        selection: dirs.state.join(SELECTION_FILE),
    })
}

/// The configuration of an empty file under the test directories.
#[cfg(test)]
pub(crate) fn test_config() -> Config {
    resolve(ConfigFile::default(), &crate::core::paths::test_dirs()).unwrap()
}

fn absolute(key: &'static str, dirs: &Dirs, path: &str) -> Result<PathBuf, ConfigError> {
    let expanded = dirs.expand(path);
    if expanded.is_absolute() {
        Ok(expanded)
    } else {
        Err(ConfigError::RelativePath {
            key,
            path: expanded,
        })
    }
}

fn patterns(
    key: &'static str,
    dirs: &Dirs,
    texts: &[String],
) -> Result<Vec<PathPattern>, ConfigError> {
    texts
        .iter()
        .map(|text| {
            let expanded = dirs.expand_pattern(text);
            if !expanded.starts_with('/') {
                return Err(ConfigError::RelativePath {
                    key,
                    path: expanded.into(),
                });
            }
            PathPattern::new(&expanded).map_err(|source| ConfigError::Pattern {
                key,
                pattern: expanded,
                source,
            })
        })
        .collect()
}

fn pattern_texts(patterns: &[PathPattern]) -> Vec<String> {
    patterns
        .iter()
        .map(|pattern| pattern.as_str().to_owned())
        .collect()
}

fn path_text(path: &Path) -> Result<String, ConfigError> {
    path.to_str()
        .map(ToOwned::to_owned)
        .ok_or_else(|| ConfigError::NonUtf8Path {
            path: path.to_owned(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fields::FieldOwner;
    use crate::core::paths::test_dirs;

    fn parse(text: &str) -> Result<Config, ConfigError> {
        let file = toml::from_str(text).map_err(|source| ConfigError::Parse {
            path: PathBuf::new(),
            source,
        })?;
        resolve(file, &test_dirs())
    }

    fn patterns(texts: &[&str]) -> Vec<PathPattern> {
        texts
            .iter()
            .map(|text| PathPattern::new(text).unwrap())
            .collect()
    }

    #[test]
    fn the_audiobook_and_ignore_patterns_and_the_settle_time_replace_their_defaults() {
        let config = parse(
            "[intake]\naudiobooks = [\"~/Downloads/audiobooks/*\"]\n\
             ignore = [\"~/Downloads/incomplete\", \"/srv/**/*.tmp\"]\n\
             settle_seconds = 5",
        )
        .unwrap();
        assert_eq!(
            (
                config.intake.audiobooks,
                config.intake.ignore,
                config.intake.settle
            ),
            (
                patterns(&["/home/u/Downloads/audiobooks/*"]),
                patterns(&["/home/u/Downloads/incomplete", "/srv/**/*.tmp"]),
                Duration::from_secs(5)
            )
        );
    }

    #[test]
    fn an_empty_inbox_list_reads_no_folder() {
        assert_eq!(parse("[intake]\ninbox = []").unwrap().intake.inbox, []);
    }

    #[test]
    fn an_empty_file_has_the_defaults() {
        let config = parse("").unwrap();
        assert_eq!(
            (
                config.archive,
                config.intake,
                config.server,
                config.sources,
                config.naming
            ),
            (
                Archive {
                    root: "/home/u/.local/share/folio/books".into(),
                    database: "/home/u/.local/share/folio/books/catalog.db".into(),
                    covers: "/home/u/.local/share/folio/covers".into(),
                },
                Intake {
                    inbox: vec![PathPattern::new("/home/u/Downloads").unwrap()],
                    audiobooks: vec![],
                    ignore: vec![],
                    settle: Duration::from_secs(30),
                    captures: "/home/u/.local/share/folio/captures".into(),
                    apply_threshold: 0.7,
                    watch: true,
                    auto_apply: true,
                },
                Server {
                    ui: "127.0.0.1:8350".parse().unwrap(),
                    capture: "127.0.0.1:8351".parse().unwrap(),
                    hosts: vec![],
                },
                Sources {
                    user_agent_contact: None,
                    openlibrary: Source { enabled: true },
                    loc: Source { enabled: true },
                    locnames: Source { enabled: true },
                    wikidata: Source { enabled: true },
                },
                NamingOptions {
                    title_case: true,
                    item_id: true,
                },
            )
        );
        assert_eq!(
            config.checks.malware,
            Malware {
                enabled: true,
                signature_max_age_days: 3,
                parallel_scans: 8,
            }
        );
        assert_eq!(
            config.appearance,
            Appearance {
                theme: "default".into(),
                themes_dir: "/home/u/.config/folio/themes".into(),
                selection: "/home/u/.local/state/folio/appearance.toml".into(),
            }
        );
        assert_eq!(config.fields.iter().count(), 10);
        assert_eq!(config.genres.iter().count(), 23);
        assert_eq!(config.forms.iter().count(), 12);
        assert_eq!(config.forms.monograph_fallback, "nonfiction");
    }

    #[test]
    fn every_key_replaces_its_default() {
        let config = parse(
            r#"
            [archive]
            root = "~/books"
            database = "/var/lib/folio/catalog.db"
            covers = "/var/cache/folio/covers"

            [intake]
            inbox = ["~/Downloads", "/srv/inbox/**"]
            captures = "/srv/captures"
            apply_threshold = 0.9
            watch = false
            auto_apply = false

            [server]
            ui = "0.0.0.0:9000"
            capture = "[::1]:9001"
            hosts = ["books.example"]

            [sources]
            user_agent_contact = "someone@example.org"
            openlibrary.enabled = false
            wikidata.enabled = false

            [checks.malware]
            enabled = false
            signature_max_age_days = 7
            parallel_scans = 2

            [naming]
            title_case = false
            item_id = false

            [appearance]
            theme = "dracula"
            themes_dir = "~/themes"

            [[fields]]
            name = "shelfmark"
            applies_to = "item"
            type = "text"

            [genres]
            subjects = [{ key = "poetry", label = "Poetry", lcc = ["PN1010-1525"] }]

            [forms]
            monograph_fallback = "book"
            vocabulary = [{ key = "book", label = "Book" }]
            "#,
        )
        .unwrap();
        assert_eq!(
            (
                config.archive,
                config.intake.inbox,
                config.intake.captures,
                config.intake.apply_threshold,
                (config.intake.watch, config.intake.auto_apply),
                config.server,
            ),
            (
                Archive {
                    root: "/home/u/books".into(),
                    database: "/var/lib/folio/catalog.db".into(),
                    covers: "/var/cache/folio/covers".into(),
                },
                patterns(&["/home/u/Downloads", "/srv/inbox/**"]),
                "/srv/captures".into(),
                0.9,
                (false, false),
                Server {
                    ui: "0.0.0.0:9000".parse().unwrap(),
                    capture: "[::1]:9001".parse().unwrap(),
                    hosts: vec!["books.example".into()],
                },
            )
        );
        assert_eq!(
            config.sources,
            Sources {
                user_agent_contact: Some("someone@example.org".into()),
                openlibrary: Source { enabled: false },
                loc: Source { enabled: true },
                locnames: Source { enabled: true },
                wikidata: Source { enabled: false },
            }
        );
        assert_eq!(
            config.naming,
            NamingOptions {
                title_case: false,
                item_id: false
            }
        );
        assert_eq!(
            config.checks.malware,
            Malware {
                enabled: false,
                signature_max_age_days: 7,
                parallel_scans: 2,
            }
        );
        assert_eq!(
            (
                config.appearance.theme.as_str(),
                config.appearance.themes_dir
            ),
            ("dracula", PathBuf::from("/home/u/themes"))
        );
        let shelfmark = serde_json::json!({"shelfmark": "A1"});
        let owner = FieldOwner::Item { physical: false };
        assert_eq!(
            config
                .fields
                .validate(owner, shelfmark.as_object().unwrap()),
            Ok(())
        );
        assert_eq!(
            config
                .genres
                .iter()
                .map(|rule| rule.key.as_str())
                .collect::<Vec<_>>(),
            ["poetry"]
        );
        assert_eq!(config.forms.monograph_fallback, "book");
    }

    #[test]
    fn invalid_files_are_typed_errors() {
        let cases = [
            ("port = 1", "parse"),
            ("[archive]\nroot = 1", "parse"),
            ("[server]\nui = \"localhost\"", "parse"),
            ("[sources.openlibrary]\nenable = true", "parse"),
            ("[archive]\nroot = \"books\"", "relative"),
            ("[archive]\ndatabase = \"catalog.db\"", "relative"),
            ("[intake]\ninbox = [\"/ok\", \"inbox\"]", "relative"),
            ("[intake]\ncaptures = \"~user/x\"", "relative"),
            ("[intake]\nignore = [\"incomplete\"]", "relative"),
            ("[intake]\naudiobooks = [\"audiobooks\"]", "relative"),
            ("[intake]\ninbox = [\"/d/[a\"]", "pattern"),
            ("[intake]\nignore = [\"~/{a\"]", "pattern"),
            ("[intake]\nsettle_seconds = -1", "parse"),
            ("[intake]\napply_threshold = 1.5", "threshold"),
            ("[intake]\napply_threshold = -0.1", "threshold"),
            ("[checks.malware]\nparallel_scans = 0", "parallel"),
            ("[checks.malware]\nsignature_max_age_days = -1", "parse"),
            ("[checks.malware]\nscanner = \"clamscan\"", "parse"),
            ("[appearance]\ntheme = \"Dracula\"", "theme"),
            ("[appearance]\nthemes_dir = \"themes\"", "relative"),
            ("[appearance]\nmode = \"dark\"", "parse"),
            (
                "[[fields]]\nname = \"binding\"\napplies_to = \"item\"\ntype = \"enum\"",
                "fields",
            ),
            (
                "[[fields]]\nname = \"x\"\napplies_to = \"shelf\"\ntype = \"text\"",
                "parse",
            ),
            (
                "[genres]\nsubjects = [{ key = \"a\", label = \"A\", lcc = [\"1-2\"] }]",
                "genres",
            ),
            (
                "[forms]\nmonograph_fallback = \"x\"\nvocabulary = []",
                "genres",
            ),
        ];
        for (text, expected) in cases {
            let kind = match parse(text) {
                Err(ConfigError::Parse { .. }) => "parse",
                Err(ConfigError::RelativePath { .. }) => "relative",
                Err(ConfigError::Pattern { .. }) => "pattern",
                Err(ConfigError::Fields(_)) => "fields",
                Err(ConfigError::Genres(_)) => "genres",
                Err(ConfigError::Threshold { .. }) => "threshold",
                Err(ConfigError::ParallelScans) => "parallel",
                Err(ConfigError::ThemeId { .. }) => "theme",
                other => panic!("{text}: {other:?}"),
            };
            assert_eq!(kind, expected, "{text}");
        }
    }

    #[test]
    fn the_default_file_loads_as_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, Config::default_file(&test_dirs()).unwrap()).unwrap();
        assert_eq!(
            Config::load(&path, &test_dirs()).unwrap(),
            parse("").unwrap()
        );
    }

    #[test]
    fn load_reports_a_missing_file() {
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(
            Config::load(&dir.path().join("missing.toml"), &test_dirs()),
            Err(ConfigError::Read { .. })
        ));
    }
}
