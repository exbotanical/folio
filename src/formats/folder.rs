//! Items that are folders of files, such as an audiobook: their files at every depth, their
//! total size, and their copy.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use walkdir::WalkDir;

/// A regular file of a folder item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderFile {
    /// The path below the folder, with `/` between its segments.
    pub relative: String,
    pub path: PathBuf,
}

/// The regular files at every depth below `folder`, in order of relative path. Symbolic links
/// are not followed and are not files of the folder.
///
/// # Errors
///
/// Returns the I/O error of a folder that cannot be read.
pub fn files(folder: &Path) -> io::Result<Vec<FolderFile>> {
    let mut files = Vec::new();
    for entry in WalkDir::new(folder).min_depth(1) {
        let entry = entry.map_err(io::Error::from)?;
        if !entry.file_type().is_file() {
            continue;
        }
        let relative = entry
            .path()
            .strip_prefix(folder)
            .unwrap_or(entry.path())
            .components()
            .map(|component| component.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        files.push(FolderFile {
            relative,
            path: entry.into_path(),
        });
    }
    files.sort_by(|a, b| a.relative.cmp(&b.relative));
    Ok(files)
}

/// The total size in bytes of the files.
///
/// # Errors
///
/// Returns the I/O error of a file whose size cannot be read.
pub fn size(files: &[FolderFile]) -> io::Result<u64> {
    files
        .iter()
        .map(|file| fs::metadata(&file.path).map(|metadata| metadata.len()))
        .sum()
}

/// Copies every file of the folder `source` to the same relative path below `target`, which is
/// created, with its permissions.
///
/// # Errors
///
/// Returns the I/O error of a file or folder that cannot be read or written.
pub fn copy(source: &Path, target: &Path) -> io::Result<()> {
    fs::create_dir(target)?;
    for file in files(source)? {
        let destination = target.join(&file.relative);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(&file.path, &destination)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(dir: &Path, files: &[(&str, &str)]) {
        for (name, content) in files {
            let path = dir.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
    }

    #[test]
    fn files_lists_every_regular_file_in_relative_path_order() {
        let dir = tempfile::tempdir().unwrap();
        tree(
            dir.path(),
            &[
                ("b.mp3", "bb"),
                ("CD2/01.mp3", "c"),
                ("CD1/01.mp3", "a"),
                (".hidden", "h"),
                ("CD1/art/cover.jpg", "jpeg"),
            ],
        );
        std::os::unix::fs::symlink(dir.path().join("b.mp3"), dir.path().join("link.mp3")).unwrap();
        let listed = files(dir.path()).unwrap();
        let relative: Vec<&str> = listed.iter().map(|file| file.relative.as_str()).collect();
        assert_eq!(
            (relative, size(&listed).unwrap()),
            (
                vec![
                    ".hidden",
                    "CD1/01.mp3",
                    "CD1/art/cover.jpg",
                    "CD2/01.mp3",
                    "b.mp3"
                ],
                9
            )
        );
    }

    #[test]
    fn copy_reproduces_the_tree_and_refuses_an_existing_target() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source");
        tree(&source, &[("01.mp3", "one"), ("Disc 2/01.mp3", "two")]);
        let target = dir.path().join("target");
        copy(&source, &target).unwrap();
        let copied: Vec<(String, String)> = files(&target)
            .unwrap()
            .into_iter()
            .map(|file| (file.relative, fs::read_to_string(file.path).unwrap()))
            .collect();
        assert_eq!(
            copied,
            [
                ("01.mp3".to_owned(), "one".to_owned()),
                ("Disc 2/01.mp3".to_owned(), "two".to_owned())
            ]
        );
        assert!(copy(&source, &target).is_err());
    }

    #[test]
    fn a_missing_folder_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        assert!(files(&dir.path().join("missing")).is_err());
    }
}
