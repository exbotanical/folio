//! Captures: the copies that the phone app records and the manager's physical-item form enters,
//! each under a UUID that makes a repeated upload a no-op, with its photos stored under
//! `intake.captures`.

use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::json;
use utoipa::ToSchema;
use uuid::Uuid;

use super::review::identify;
use super::{Intake, IntakeError};
use crate::core::fields::FieldValues;
use crate::core::isbn;
use crate::core::model::intake::{
    IntakeEntry, IntakeId, IntakeOrigin, IntakeStatus, StoredIntakeEntry,
};
use crate::formats::digest;
use crate::store;
use crate::store::intake::StoredPhoto;

/// The photo types that a capture accepts, with the extension each is stored under.
const PHOTO_TYPES: [(&str, &str); 5] = [
    ("image/jpeg", "jpg"),
    ("image/png", "png"),
    ("image/webp", "webp"),
    ("image/avif", "avif"),
    ("image/heic", "heic"),
];

/// The fields of a capture as the client sends them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Capture {
    /// The key that the client generates for the capture.
    pub uuid: Uuid,
    /// The ISBN that the barcode or the person gave.
    #[serde(default)]
    pub isbn: Option<String>,
    /// The values of the copy fields.
    #[serde(default)]
    #[schema(value_type = Object)]
    pub fields: FieldValues,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(flatten)]
    pub details: CaptureDetails,
}

/// The bibliographic values of a capture that the ISBN lookup filled or the person typed. Each
/// value that is given and differs from the top candidate's replaces it in the draft, and without
/// a candidate the draft is made of them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct CaptureDetails {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub subtitle: Option<String>,
    /// The names of the authors in order.
    #[serde(default)]
    pub creators: Vec<String>,
    #[serde(default)]
    pub publisher: Option<String>,
    #[serde(default)]
    pub year: Option<i32>,
}

/// A photo of a capture as uploaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Photo {
    pub content_type: String,
    pub bytes: Vec<u8>,
}

/// The acknowledgement of a capture, the same for every upload of one UUID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct CaptureAck {
    pub uuid: Uuid,
    pub entry: IntakeId,
}

/// A capture that this server does not accept.
#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    #[error("{content_type} is not a photo type that a capture accepts")]
    PhotoType { content_type: String },

    #[error("{isbn} is not a valid ISBN")]
    Isbn { isbn: String },

    #[error("every lookup failed: {errors}")]
    Lookup { errors: String },

    #[error(transparent)]
    Intake(#[from] IntakeError),
}

impl From<store::Error> for CaptureError {
    fn from(error: store::Error) -> Self {
        Self::Intake(error.into())
    }
}

/// Records a capture as a pending entry with its photos, or returns the acknowledgement of the
/// stored capture with the same UUID without writing anything.
///
/// # Errors
///
/// Returns [`CaptureError::PhotoType`] for a photo of another type, and [`CaptureError::Intake`]
/// when a photo cannot be written or a query fails.
pub async fn record(
    intake: &Intake,
    capture: &Capture,
    photos: Vec<Photo>,
) -> Result<CaptureAck, CaptureError> {
    let ack = |entry| CaptureAck {
        uuid: capture.uuid,
        entry,
    };
    if let Some(id) = store::intake::capture_id(&intake.pool, capture.uuid).await? {
        return Ok(ack(id));
    }
    let extensions = photos
        .iter()
        .map(|photo| extension(&photo.content_type))
        .collect::<Result<Vec<_>, _>>()?;
    let folder = intake.config.intake.captures.clone();
    let uuid = capture.uuid;
    let stored =
        tokio::task::spawn_blocking(move || store_photos(&folder, uuid, &photos, &extensions))
            .await
            .map_err(IntakeError::from)??;
    let payload = json!(capture);
    let entry = IntakeEntry {
        origin: IntakeOrigin::Capture { uuid, payload },
        status: IntakeStatus::Pending,
        proposal: None,
        error: None,
    };
    let created = {
        let mut conn = store::acquire(&intake.pool).await?;
        store::intake::create_capture(&mut conn, &entry, &stored).await
    };
    match created {
        Ok(id) => Ok(ack(id)),
        Err(store::Error::Conflict { entity }) => {
            let stored = store::intake::capture_id(&intake.pool, uuid).await?;
            stored
                .map(ack)
                .ok_or_else(|| store::Error::Conflict { entity }.into())
        }
        Err(error) => Err(error.into()),
    }
}

/// Records a physical copy that the manager enters by ISBN, with its copy fields, and
/// identifies it.
///
/// # Errors
///
/// Returns [`CaptureError::Isbn`] for an invalid ISBN, and the errors of [`record`] and
/// [`identify`].
pub async fn physical(
    intake: &Intake,
    isbn: &str,
    fields: FieldValues,
    notes: Option<String>,
) -> Result<StoredIntakeEntry, CaptureError> {
    let isbn = isbn::normalize(isbn).map_err(|_| CaptureError::Isbn {
        isbn: isbn.to_owned(),
    })?;
    let capture = Capture {
        uuid: Uuid::new_v4(),
        isbn: Some(isbn),
        fields,
        notes,
        details: CaptureDetails::default(),
    };
    let ack = record(intake, &capture, Vec::new()).await?;
    Ok(identify(intake, ack.entry).await?)
}

/// The file of a stored photo under the capture folder `folder`, with its image type by its
/// extension, or `None` for a stored path that leaves the folder or has another extension.
#[must_use]
pub fn photo_file(folder: &Path, stored: &str) -> Option<(PathBuf, &'static str)> {
    let relative = Path::new(stored);
    if !relative
        .components()
        .all(|component| matches!(component, Component::Normal(_)))
    {
        return None;
    }
    let extension = relative.extension()?.to_str()?;
    let (content_type, _) = PHOTO_TYPES.iter().find(|(_, known)| *known == extension)?;
    Some((folder.join(relative), content_type))
}

fn extension(content_type: &str) -> Result<&'static str, CaptureError> {
    let essence = content_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    PHOTO_TYPES
        .iter()
        .find(|(photo_type, _)| *photo_type == essence)
        .map(|(_, extension)| *extension)
        .ok_or_else(|| CaptureError::PhotoType {
            content_type: content_type.to_owned(),
        })
}

/// Writes each photo to `<folder>/<uuid>/<position>.<extension>` and returns the paths relative
/// to `folder` with the SHA-256 of each photo.
fn store_photos(
    folder: &Path,
    uuid: Uuid,
    photos: &[Photo],
    extensions: &[&str],
) -> Result<Vec<StoredPhoto>, IntakeError> {
    let directory = folder.join(uuid.hyphenated().to_string());
    if !photos.is_empty() {
        fs::create_dir_all(&directory).map_err(IntakeError::io(&directory))?;
    }
    photos
        .iter()
        .zip(extensions)
        .enumerate()
        .map(|(position, (photo, extension))| {
            let name = format!("{position}.{extension}");
            write_photo(&directory.join(&name), &photo.bytes)?;
            Ok(StoredPhoto {
                path: format!("{}/{name}", uuid.hyphenated()),
                sha256: Some(digest::sha256_of(&photo.bytes)),
            })
        })
        .collect()
}

fn write_photo(path: &Path, bytes: &[u8]) -> Result<(), IntakeError> {
    let directory = path.parent().unwrap_or(Path::new("."));
    let mut file =
        tempfile::NamedTempFile::new_in(directory).map_err(IntakeError::io(directory))?;
    file.write_all(bytes)
        .and_then(|()| file.as_file().sync_all())
        .map_err(IntakeError::io(path))?;
    file.persist(path)
        .map_err(|error| IntakeError::io(path)(error.error))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_photo_file_stays_in_the_capture_folder_and_has_an_accepted_type() {
        let folder = Path::new("/captures");
        let cases = [
            ("5f0c/0.jpg", Some(("/captures/5f0c/0.jpg", "image/jpeg"))),
            ("5f0c/1.heic", Some(("/captures/5f0c/1.heic", "image/heic"))),
            ("5f0c/0.pdf", None),
            ("5f0c/0", None),
            ("../5f0c/0.jpg", None),
            ("5f0c/../../0.jpg", None),
            ("/etc/0.jpg", None),
            ("./0.jpg", None),
        ];
        for (stored, expected) in cases {
            let expected = expected.map(|(path, content_type)| (PathBuf::from(path), content_type));
            assert_eq!(photo_file(folder, stored), expected, "{stored}");
        }
    }
}
