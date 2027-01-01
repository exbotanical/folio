//! The copy of an inbox file into the archive root under its standard name, with metadata
//! embedded unless a write block keeps its bytes unchanged.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use crate::core::model::item::ItemFile;
use crate::formats::{Format, Metadata, WriteBlock, digest};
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

    /// Writes the copy beside its target, checks that it reads back, and renames it to the
    /// target, which must not exist; then records its size and digests. A failure leaves no
    /// file behind.
    pub(super) fn run(&self) -> Result<ItemFile, IntakeError> {
        let target = self.target();
        if target.exists() {
            return Err(IntakeError::Exists { path: target });
        }
        let permissions = fs::metadata(&self.source)
            .map_err(IntakeError::io(&self.source))?
            .permissions();
        let mut temporary = tempfile::Builder::new()
            .prefix(".folio-")
            .tempfile_in(&self.root)
            .map_err(IntakeError::io(&self.root))?;
        match self.write_block {
            Some(_) => File::open(&self.source)
                .and_then(|mut source| io::copy(&mut source, temporary.as_file_mut()))
                .map(drop)
                .map_err(IntakeError::io(&self.source))?,
            None => self
                .format
                .encode(&self.source, &self.metadata, temporary.as_file_mut())
                .map_err(IntakeError::format(&self.source))?,
        }
        temporary
            .as_file()
            .sync_all()
            .and_then(|()| fs::set_permissions(temporary.path(), permissions))
            .map_err(IntakeError::io(temporary.path()))?;
        self.format
            .read(temporary.path())
            .map_err(IntakeError::format(temporary.path()))?;
        temporary
            .persist_noclobber(&target)
            .map_err(|error| match error.error.kind() {
                io::ErrorKind::AlreadyExists => IntakeError::Exists {
                    path: target.clone(),
                },
                _ => IntakeError::io(&target)(error.error),
            })?;
        self.record(&target).inspect_err(|_| {
            let _ = fs::remove_file(&target);
        })
    }

    fn record(&self, target: &Path) -> Result<ItemFile, IntakeError> {
        let io = IntakeError::io(target);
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
            partial_md5,
        })
    }
}
