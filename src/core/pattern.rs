//! Glob patterns over absolute paths, which name the inbox and the paths that it ignores.

use std::path::{Path, PathBuf};

use globset::{GlobBuilder, GlobMatcher};

/// The characters that make a path segment a glob rather than a literal name.
const GLOB_CHARACTERS: [char; 7] = ['*', '?', '[', ']', '{', '}', '\\'];
const RECURSIVE: &str = "**";

/// A glob pattern over absolute paths: `*`, `?`, `[...]`, and `{a,b}` match within one path
/// segment, and a `**` segment matches any number of segments.
#[derive(Debug, Clone)]
pub struct PathPattern {
    text: String,
    matcher: GlobMatcher,
}

impl PartialEq for PathPattern {
    fn eq(&self, other: &Self) -> bool {
        self.text == other.text
    }
}

impl PathPattern {
    /// Compiles `text` without its trailing slashes.
    ///
    /// # Errors
    ///
    /// Returns the [`globset::Error`] of a pattern that does not compile.
    pub fn new(text: &str) -> Result<Self, globset::Error> {
        let trimmed = text.trim_end_matches('/');
        let text = if trimmed.is_empty() { "/" } else { trimmed };
        let matcher = GlobBuilder::new(text)
            .literal_separator(true)
            .build()?
            .compile_matcher();
        Ok(Self {
            text: text.to_owned(),
            matcher,
        })
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.text
    }

    #[must_use]
    pub fn is_match(&self, path: &Path) -> bool {
        self.matcher.is_match(path)
    }

    /// Whether the pattern matches `path` or a folder that contains it.
    #[must_use]
    pub fn covers(&self, path: &Path) -> bool {
        path.ancestors().any(|ancestor| self.is_match(ancestor))
    }

    /// The folder of the leading segments without a glob character, under which every match is.
    #[must_use]
    pub fn base(&self) -> PathBuf {
        let literal: Vec<&str> = self
            .text
            .split('/')
            .take_while(|segment| !is_glob(segment))
            .collect();
        match literal.join("/") {
            base if base.is_empty() => PathBuf::from("/"),
            base => PathBuf::from(base),
        }
    }

    /// The most segments that a match can have below [`Self::base`], or `None` when a `**`
    /// segment makes the depth unbounded.
    #[must_use]
    pub fn depth(&self) -> Option<usize> {
        let below = self.text.split('/').skip_while(|segment| !is_glob(segment));
        let mut depth = 0;
        for segment in below {
            if segment == RECURSIVE {
                return None;
            }
            depth += 1;
        }
        Some(depth)
    }
}

fn is_glob(segment: &str) -> bool {
    segment.contains(GLOB_CHARACTERS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_base_is_the_literal_folder_and_the_depth_counts_the_glob_segments() {
        let cases = [
            ("/home/u/Downloads", "/home/u/Downloads", Some(0)),
            ("/home/u/Downloads/", "/home/u/Downloads", Some(0)),
            ("/home/u/Downloads/*.epub", "/home/u/Downloads", Some(1)),
            ("/home/u/*/books/*", "/home/u", Some(3)),
            (
                "/home/u/Downloads/soulseek/**",
                "/home/u/Downloads/soulseek",
                None,
            ),
            ("/home/u/**/*.pdf", "/home/u", None),
            ("/*", "/", Some(1)),
        ];
        for (text, base, depth) in cases {
            let pattern = PathPattern::new(text).unwrap();
            assert_eq!(
                (pattern.base(), pattern.depth()),
                (PathBuf::from(base), depth),
                "{text}"
            );
        }
    }

    #[test]
    fn a_single_star_stays_within_a_segment_and_a_double_star_crosses_segments() {
        let cases = [
            ("/d/*.epub", "/d/a.epub", true),
            ("/d/*.epub", "/d/x/a.epub", false),
            ("/d/**", "/d/x/y/a.epub", true),
            ("/d/**", "/d", false),
            ("/d", "/d", true),
            ("/d", "/d/a.epub", false),
            ("/d/{a,b}.pdf", "/d/b.pdf", true),
        ];
        for (text, path, expected) in cases {
            let pattern = PathPattern::new(text).unwrap();
            assert_eq!(pattern.is_match(Path::new(path)), expected, "{text} {path}");
        }
    }

    #[test]
    fn a_pattern_covers_the_paths_below_a_folder_it_matches() {
        let pattern = PathPattern::new("/d/incomplete").unwrap();
        let cases = [
            ("/d/incomplete", true),
            ("/d/incomplete/x/a.epub", true),
            ("/d/incompleteness", false),
            ("/d", false),
        ];
        for (path, expected) in cases {
            assert_eq!(pattern.covers(Path::new(path)), expected, "{path}");
        }
    }

    #[test]
    fn an_unclosed_class_does_not_compile() {
        assert!(PathPattern::new("/d/[a").is_err());
    }
}
