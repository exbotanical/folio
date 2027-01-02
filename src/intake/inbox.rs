//! The files that the inbox patterns name: a pattern that matches a folder names the files
//! directly in it, and a pattern that matches a file names that file; and the folders that the
//! audiobook patterns name. The ignore patterns, hidden names, and the names that browsers and
//! download clients give partial files are never read.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use walkdir::WalkDir;

use crate::core::pattern::PathPattern;

/// The name endings of files that a browser or download client is still writing.
const PARTIAL_ENDINGS: [&str; 4] = [".part", ".crdownload", ".download", ".tmp"];

/// The paths of the files that `inbox` names and `ignore` does not cover, in path order. A folder
/// or file that disappears while it is read is left out.
///
/// # Errors
///
/// Returns the path and the I/O error of a folder that cannot be read.
pub fn files(
    inbox: &[PathPattern],
    ignore: &[PathPattern],
) -> Result<BTreeSet<PathBuf>, (PathBuf, io::Error)> {
    let mut found = BTreeSet::new();
    for pattern in inbox {
        for (path, is_folder) in matches(pattern, ignore)? {
            if is_folder {
                found.extend(folder_files(&path, ignore)?);
            } else {
                found.insert(path);
            }
        }
    }
    Ok(found)
}

/// The folders that the `audiobooks` patterns match and `ignore` does not cover, in path order,
/// each without the folders inside it, such as its disc subfolders, that a pattern also matches.
/// A file that the patterns match is left out.
///
/// # Errors
///
/// Returns the path and the I/O error of a folder that cannot be read.
pub fn folders(
    audiobooks: &[PathPattern],
    ignore: &[PathPattern],
) -> Result<BTreeSet<PathBuf>, (PathBuf, io::Error)> {
    let mut found = BTreeSet::new();
    for pattern in audiobooks {
        for (path, is_folder) in matches(pattern, ignore)? {
            if is_folder {
                found.insert(path);
            }
        }
    }
    let inner: Vec<PathBuf> = found
        .iter()
        .filter(|path| {
            path.ancestors()
                .skip(1)
                .any(|ancestor| found.contains(ancestor))
        })
        .cloned()
        .collect();
    for path in inner {
        found.remove(&path);
    }
    Ok(found)
}

/// Whether the name of a file or folder is hidden or marks a file that is still being written.
#[must_use]
pub fn is_skipped(name: &OsStr) -> bool {
    name.to_string_lossy().starts_with('.') || is_partial(name)
}

/// Whether the name marks a file that a browser or download client is still writing.
#[must_use]
pub fn is_partial(name: &OsStr) -> bool {
    let name = name.to_string_lossy().to_lowercase();
    PARTIAL_ENDINGS.iter().any(|ending| name.ends_with(ending))
}

/// The folders and regular files that `pattern` matches, each with whether it is a folder,
/// walking only below the pattern's base and no deeper than its depth, and never into a skipped
/// or ignored entry.
fn matches(
    pattern: &PathPattern,
    ignore: &[PathPattern],
) -> Result<Vec<(PathBuf, bool)>, (PathBuf, io::Error)> {
    let base = pattern.base();
    if is_ignored(&base, ignore) {
        return Ok(Vec::new());
    }
    let walk = WalkDir::new(&base)
        .max_depth(pattern.depth().unwrap_or(usize::MAX))
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|entry| {
            entry.depth() == 0
                || !(is_skipped(entry.file_name()) || is_ignored(entry.path(), ignore))
        });
    let mut matched = Vec::new();
    for entry in walk {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error)
                if error.io_error().map(io::Error::kind) == Some(io::ErrorKind::NotFound) =>
            {
                continue;
            }
            Err(error) => {
                let path = error.path().unwrap_or(&base).to_owned();
                return Err((path, error.into()));
            }
        };
        let kind = entry.file_type();
        if (kind.is_dir() || kind.is_file()) && pattern.is_match(entry.path()) {
            matched.push((entry.into_path(), kind.is_dir()));
        }
    }
    Ok(matched)
}

/// The regular files directly in `folder` that are neither skipped nor ignored.
fn folder_files(
    folder: &Path,
    ignore: &[PathPattern],
) -> Result<Vec<PathBuf>, (PathBuf, io::Error)> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err((folder.to_owned(), error)),
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| (folder.to_owned(), error))?;
        let is_file = entry.file_type().is_ok_and(|kind| kind.is_file());
        let path = entry.path();
        if is_file && !is_skipped(&entry.file_name()) && !is_ignored(&path, ignore) {
            files.push(path);
        }
    }
    Ok(files)
}

fn is_ignored(path: &Path, ignore: &[PathPattern]) -> bool {
    ignore.iter().any(|pattern| pattern.covers(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tree of empty files under a temporary folder.
    fn tree(files: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for file in files {
            let path = dir.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }
        dir
    }

    fn compiled(root: &Path, texts: &[&str]) -> Vec<PathPattern> {
        texts
            .iter()
            .map(|text| PathPattern::new(&format!("{}/{text}", root.display())).unwrap())
            .collect()
    }

    #[test]
    fn inbox_and_ignore_patterns_select_the_files() {
        type Case<'a> = (&'a [&'a str], &'a [&'a str], &'a [&'a str]);
        let dir = tree(&[
            "d/a.epub",
            "d/b.pdf",
            "d/.hidden.epub",
            "d/c.epub.part",
            "d/e.pdf.crdownload",
            "d/f.tmp",
            "d/sub/g.epub",
            "d/s/h.epub",
            "d/s/x/i.pdf",
            "d/s/incomplete/j.epub",
            "d/s/received/k.epub",
            "d/s/received/deep/l.epub",
            "d/s/.cache/m.epub",
            "d/s/n.epub.download/n.epub",
            "d/s/x/notes.txt",
        ]);
        let cases: [Case; 7] = [
            (&["d"], &[], &["d/a.epub", "d/b.pdf"]),
            (
                &["d", "d/s/**"],
                &["d/s/incomplete", "d/s/received"],
                &[
                    "d/a.epub",
                    "d/b.pdf",
                    "d/s/h.epub",
                    "d/s/x/i.pdf",
                    "d/s/x/notes.txt",
                ],
            ),
            (
                &["d/s/**"],
                &[],
                &[
                    "d/s/h.epub",
                    "d/s/incomplete/j.epub",
                    "d/s/received/deep/l.epub",
                    "d/s/received/k.epub",
                    "d/s/x/i.pdf",
                    "d/s/x/notes.txt",
                ],
            ),
            (
                &["d", "d/s/**"],
                &["**/*.pdf", "**/*.txt", "d/s/*"],
                &["d/a.epub"],
            ),
            (&["d/*.pdf", "d/s/h.epub"], &[], &["d/b.pdf", "d/s/h.epub"]),
            (&["d/s/incomplete/**"], &["d/s/incomplete"], &[]),
            (&["missing", "d/missing/**"], &[], &[]),
        ];
        for (inbox, ignore, expected) in cases {
            let found = files(&compiled(dir.path(), inbox), &compiled(dir.path(), ignore)).unwrap();
            let expected: BTreeSet<PathBuf> =
                expected.iter().map(|path| dir.path().join(path)).collect();
            assert_eq!(found, expected, "{inbox:?} {ignore:?}");
        }
    }

    #[test]
    fn audiobook_patterns_select_the_outermost_folders() {
        type Case<'a> = (&'a [&'a str], &'a [&'a str], &'a [&'a str]);
        let dir = tree(&[
            "a/Book One/01.mp3",
            "a/Book Two/CD1/01.mp3",
            "a/Book Two/CD2/01.mp3",
            "a/.hidden/01.mp3",
            "a/loose.m4b",
            "a/incomplete/Book/01.mp3",
            "music/Album/01.flac",
        ]);
        let cases: [Case; 5] = [
            (&["a/*"], &[], &["a/Book One", "a/Book Two", "a/incomplete"]),
            (&["a/*"], &["a/incomplete"], &["a/Book One", "a/Book Two"]),
            (&["a/**"], &["a/incomplete"], &["a/Book One", "a/Book Two"]),
            (&["a/Book Two"], &[], &["a/Book Two"]),
            (&[], &[], &[]),
        ];
        for (audiobooks, ignore, expected) in cases {
            let found = folders(
                &compiled(dir.path(), audiobooks),
                &compiled(dir.path(), ignore),
            )
            .unwrap();
            let expected: BTreeSet<PathBuf> =
                expected.iter().map(|path| dir.path().join(path)).collect();
            assert_eq!(found, expected, "{audiobooks:?} {ignore:?}");
        }
    }

    #[test]
    fn hidden_and_partial_names_are_skipped() {
        let cases = [
            (".hidden.epub", true),
            ("a.epub.part", true),
            ("a.PDF.CRDOWNLOAD", true),
            ("a.epub.download", true),
            ("upload.tmp", true),
            ("a.epub", false),
            ("partial.epub", false),
        ];
        for (name, expected) in cases {
            assert_eq!(is_skipped(OsStr::new(name)), expected, "{name}");
        }
    }
}
