//! Replacement of a file by a new version written beside it.

use std::fs::{self, File};
use std::path::Path;

use super::FormatError;

/// Writes a new version of the file at `path` with `encode` to a temporary file in the same
/// directory, checks it with `verify`, gives it the original's permissions, and renames it over
/// the original. On any failure the temporary file is removed and the original is unchanged.
pub(super) fn replace(
    path: &Path,
    encode: impl FnOnce(&mut File) -> Result<(), FormatError>,
    verify: impl FnOnce(&Path) -> Result<(), FormatError>,
) -> Result<(), FormatError> {
    let directory = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let permissions = fs::metadata(path)
        .map_err(FormatError::io(path))?
        .permissions();
    let mut temporary = tempfile::Builder::new()
        .prefix(".folio-")
        .tempfile_in(directory)
        .map_err(FormatError::io(directory))?;
    encode(temporary.as_file_mut())?;
    temporary
        .as_file()
        .sync_all()
        .map_err(FormatError::io(temporary.path()))?;
    verify(temporary.path())?;
    fs::set_permissions(temporary.path(), permissions)
        .map_err(FormatError::io(temporary.path()))?;
    temporary
        .persist(path)
        .map_err(|error| FormatError::io(path)(error.error))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn names(directory: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(directory)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn replace_renames_the_verified_file_over_the_original_with_its_permissions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("book.pdf");
        fs::write(&path, "old").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        replace(
            &path,
            |file| {
                file.write_all(b"new").unwrap();
                Ok(())
            },
            |written| {
                assert_eq!(fs::read_to_string(written).unwrap(), "new");
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(
            (
                fs::read_to_string(&path).unwrap(),
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                names(dir.path()),
            ),
            ("new".to_owned(), 0o640, vec!["book.pdf".to_owned()])
        );
    }

    #[test]
    fn a_failed_encode_or_verify_leaves_the_original_and_no_temporary_file() {
        let malformed = || FormatError::Malformed { reason: "test" };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("book.pdf");
        fs::write(&path, "old").unwrap();
        let encode_fails = replace(
            &path,
            |file| {
                file.write_all(b"partial").unwrap();
                Err(malformed())
            },
            |_| Ok(()),
        );
        let verify_fails = replace(
            &path,
            |file| {
                file.write_all(b"new").unwrap();
                Ok(())
            },
            |_| Err(malformed()),
        );
        assert!(matches!(encode_fails, Err(FormatError::Malformed { .. })));
        assert!(matches!(verify_fails, Err(FormatError::Malformed { .. })));
        assert_eq!(
            (fs::read_to_string(&path).unwrap(), names(dir.path())),
            ("old".to_owned(), vec!["book.pdf".to_owned()])
        );
    }

    #[test]
    fn a_missing_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let result = replace(&dir.path().join("missing.pdf"), |_| Ok(()), |_| Ok(()));
        assert!(matches!(result, Err(FormatError::Io { .. })));
    }
}
