//! The copy of an inbox file or audiobook folder into the archive root under its standard name,
//! with metadata embedded unless a write block keeps its bytes unchanged.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use tempfile::TempPath;

use crate::core::model::item::ItemFile;
use crate::formats::{Format, Metadata, WriteBlock, audiobook, digest, folder};
use crate::intake::IntakeError;

/// What a copy reads and where it goes.
pub(super) struct Copy {
    pub source: PathBuf,
    pub root: PathBuf,
    pub name: String,
    pub format: &'static dyn Format,
    pub metadata: Metadata,
    pub write_block: Option<WriteBlock>,
}

impl Copy {
    /// The path of the copy.
    pub(super) fn target(&self) -> PathBuf {
        self.root.join(&self.name)
    }

    /// Writes the copy in a staging folder in the archive root, checks that it reads back, and
    /// renames it to the target, which must not exist; then records its size and digests. A
    /// failure leaves nothing behind.
    pub(super) fn run(&self) -> Result<ItemFile, IntakeError> {
        let target = self.target();
        if fs::symlink_metadata(&target).is_ok() {
            return Err(IntakeError::Exists { path: target });
        }
        let staging = tempfile::Builder::new()
            .prefix(".folio-")
            .tempdir_in(&self.root)
            .map_err(IntakeError::io(&self.root))?;
        let staged = staging.path().join("copy");
        let metadata = self.write_block.is_none().then_some(&self.metadata);
        self.format
            .stage(&self.source, metadata, &staged)
            .map_err(IntakeError::format(&self.source))?;
        persist(&staged, &target)?;
        self.record(&target).inspect_err(|_| remove(&target))
    }

    fn record(&self, target: &Path) -> Result<ItemFile, IntakeError> {
        let io = IntakeError::io(target);
        if target.is_dir() {
            let measured = folder::files(target)
                .and_then(|files| Ok((folder::size(&files)?, digest::listing(&files)?)));
            let (byte_size, listing) = measured.map_err(io)?;
            let audio = audiobook::summary(target).map_err(IntakeError::format(target))?;
            return Ok(ItemFile {
                path: self.name.clone(),
                format: self.format.name().to_owned(),
                byte_size,
                sha256: digest::listing_sha256(&listing),
                partial_md5: None,
                audio: Some(audio),
            });
        }
        let measured = fs::metadata(target).and_then(|metadata| {
            Ok((
                metadata.len(),
                digest::sha256(target)?,
                digest::partial_md5(target)?,
            ))
        });
        let (byte_size, sha256, partial_md5) = measured.map_err(io)?;
        Ok(ItemFile {
            path: self.name.clone(),
            format: self.format.name().to_owned(),
            byte_size,
            sha256,
            partial_md5: Some(partial_md5),
            audio: None,
        })
    }
}

/// Removes the file or folder at `path`, ignoring a failure.
pub(super) fn remove(path: &Path) {
    let _ = if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
}

/// Renames the staged copy to `target` unless a file or folder has that name.
fn persist(staged: &Path, target: &Path) -> Result<(), IntakeError> {
    let exists = || IntakeError::Exists {
        path: target.to_owned(),
    };
    if staged.is_dir() {
        if fs::symlink_metadata(target).is_ok() {
            return Err(exists());
        }
        return fs::rename(staged, target).map_err(IntakeError::io(target));
    }
    let staged = TempPath::try_from_path(staged).map_err(IntakeError::io(staged))?;
    staged
        .persist_noclobber(target)
        .map_err(|error| match error.error.kind() {
            io::ErrorKind::AlreadyExists => exists(),
            _ => IntakeError::io(target)(error.error),
        })
}
