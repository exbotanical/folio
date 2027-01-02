use std::env;
use std::ffi::OsString;
use std::path::PathBuf;

/// The home directory is unset, empty, or not valid UTF-8.
#[derive(Debug, thiserror::Error)]
#[error("HOME is unset, empty, or not valid UTF-8")]
pub struct NoHome;

/// The home, configuration, data, and state directories, read from the environment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dirs {
    pub home: String,
    pub config: PathBuf,
    pub data: PathBuf,
    pub state: PathBuf,
}

impl Dirs {
    /// Reads `HOME`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, and `XDG_STATE_HOME`. The XDG Base
    /// Directory specification makes a relative XDG path invalid, so such a value is ignored.
    ///
    /// # Errors
    ///
    /// Returns [`NoHome`] when `HOME` is unset, empty, or not UTF-8.
    pub fn from_env() -> Result<Self, NoHome> {
        Self::from_vars(
            env::var_os("HOME"),
            env::var_os("XDG_CONFIG_HOME"),
            env::var_os("XDG_DATA_HOME"),
            env::var_os("XDG_STATE_HOME"),
        )
    }

    fn from_vars(
        home: Option<OsString>,
        config: Option<OsString>,
        data: Option<OsString>,
        state: Option<OsString>,
    ) -> Result<Self, NoHome> {
        let home = home
            .filter(|value| !value.is_empty())
            .ok_or(NoHome)?
            .into_string()
            .map_err(|_| NoHome)?;
        let xdg = |value: Option<OsString>, fallback: &str| {
            value
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .unwrap_or_else(|| PathBuf::from(&home).join(fallback))
        };
        Ok(Self {
            config: xdg(config, ".config"),
            data: xdg(data, ".local/share"),
            state: xdg(state, ".local/state"),
            home,
        })
    }

    /// The configuration file that every command reads by default.
    #[must_use]
    pub fn config_file(&self) -> PathBuf {
        self.config.join("folio/config.toml")
    }

    /// Replaces a leading `~` with the home directory.
    #[must_use]
    pub fn expand(&self, path: &str) -> PathBuf {
        if path == "~" {
            return PathBuf::from(&self.home);
        }
        match path.strip_prefix("~/") {
            Some(rest) => PathBuf::from(&self.home).join(rest),
            None => PathBuf::from(path),
        }
    }

    /// Replaces a leading `~` of a glob pattern with the home directory, escaped so that its
    /// characters match only themselves.
    #[must_use]
    pub fn expand_pattern(&self, pattern: &str) -> String {
        if pattern == "~" {
            return globset::escape(&self.home);
        }
        match pattern.strip_prefix("~/") {
            Some(rest) => format!("{}/{rest}", globset::escape(&self.home)),
            None => pattern.to_owned(),
        }
    }
}

#[cfg(test)]
pub(crate) fn test_dirs() -> Dirs {
    Dirs {
        home: "/home/u".into(),
        config: "/home/u/.config".into(),
        data: "/home/u/.local/share".into(),
        state: "/home/u/.local/state".into(),
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::ffi::OsStringExt;

    use super::*;

    #[test]
    fn xdg_variables_replace_the_defaults_only_when_absolute() {
        let cases = [
            (
                [None, None, None],
                [
                    "/home/u/.config",
                    "/home/u/.local/share",
                    "/home/u/.local/state",
                ],
            ),
            (
                [Some("/x/config"), Some("/x/data"), Some("/x/state")],
                ["/x/config", "/x/data", "/x/state"],
            ),
            (
                [Some("relative"), Some(""), Some("state")],
                [
                    "/home/u/.config",
                    "/home/u/.local/share",
                    "/home/u/.local/state",
                ],
            ),
        ];
        for ([config, data, state], expected) in cases {
            let dirs = Dirs::from_vars(
                Some("/home/u".into()),
                config.map(Into::into),
                data.map(Into::into),
                state.map(Into::into),
            )
            .unwrap();
            assert_eq!(
                [dirs.config, dirs.data, dirs.state],
                expected.map(PathBuf::from),
                "{config:?} {data:?} {state:?}"
            );
        }
    }

    #[test]
    fn a_missing_empty_or_non_utf8_home_is_an_error() {
        for home in [
            None,
            Some(OsString::new()),
            Some(OsString::from_vec(vec![0xff])),
        ] {
            assert!(
                Dirs::from_vars(home.clone(), None, None, None).is_err(),
                "{home:?}"
            );
        }
    }

    #[test]
    fn expand_replaces_only_a_leading_tilde() {
        let dirs = test_dirs();
        let cases = [
            ("~", "/home/u"),
            ("~/books", "/home/u/books"),
            ("/srv/books", "/srv/books"),
            ("~user/books", "~user/books"),
        ];
        for (path, expected) in cases {
            assert_eq!(dirs.expand(path), PathBuf::from(expected), "{path}");
        }
    }

    #[test]
    fn expand_pattern_escapes_the_home_directory() {
        let dirs = Dirs {
            home: "/home/[u]".into(),
            ..test_dirs()
        };
        let cases = [
            ("~", "/home/[[]u[]]"),
            ("~/Downloads/**", "/home/[[]u[]]/Downloads/**"),
            ("/srv/*.pdf", "/srv/*.pdf"),
            ("~user/x", "~user/x"),
        ];
        for (pattern, expected) in cases {
            assert_eq!(dirs.expand_pattern(pattern), expected, "{pattern}");
        }
    }
}
