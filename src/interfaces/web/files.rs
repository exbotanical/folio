//! The archive files of file items at `/files/{item}`, with the content type of their format,
//! conditional requests, and byte ranges; `?download=1` serves a file as an attachment. An
//! audiobook folder is served as a ZIP archive of its files, written as it is sent.

use std::fs::File;
use std::io::{self, Write};
use std::path::{Component, Path as FilePath, PathBuf};

use axum::body::Body;
use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use tokio_util::io::{ReaderStream, SyncIoBridge, simplex};
use tower::ServiceExt;
use tower_http::services::ServeFile;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::AppState;
use super::error::ApiError;
use crate::core::model::item::ItemId;
use crate::formats::folder;
use crate::store;

/// The bytes of a ZIP archive that are written ahead of the response body.
const ZIP_BUFFER: usize = 256 * 1024;

#[derive(Debug, Deserialize)]
pub struct FileQuery {
    /// `1` serves the file as an attachment, which a browser saves instead of showing.
    download: Option<String>,
}

pub async fn serve(
    State(state): State<AppState>,
    Path(item): Path<String>,
    Query(query): Query<FileQuery>,
    request: Request,
) -> Response {
    let path = match file_path(&state, item).await {
        Ok(path) => path,
        Err(error) => return error.into_response(),
    };
    if path.is_dir() {
        return zip_response(path);
    }
    let disposition = (query.download.as_deref() == Some("1"))
        .then(|| {
            path.file_name()
                .map(|name| attachment(&name.to_string_lossy()))
        })
        .flatten();
    let mut response = match ServeFile::new(path).oneshot(request).await {
        Ok(response) => response.map(Body::new),
        Err(never) => match never {},
    };
    if let Some(value) = disposition
        && response.status().is_success()
    {
        response
            .headers_mut()
            .insert(header::CONTENT_DISPOSITION, value);
    }
    response
}

/// The absolute path of the item's file, which the catalogue records as a name in the archive
/// root, or 404 Not Found for an unknown or physical item.
pub(super) async fn file_path(state: &AppState, item: String) -> Result<PathBuf, ApiError> {
    let intake = &state.intake;
    let file = store::items::get(&mut *store::acquire(&intake.pool).await?, &ItemId(item))
        .await?
        .and_then(|stored| stored.file)
        .ok_or_else(|| ApiError::not_found("the file item"))?;
    archive_path(&intake.config.archive.root, &file.path)
        .ok_or_else(|| ApiError::not_found("the file item"))
}

/// Moves the archive files and folders with the recorded `names` to the Trash, skipping each that
/// is missing or that names nothing directly in the archive root.
pub(super) async fn trash(state: &AppState, names: &[String]) -> Result<(), ApiError> {
    let root = &state.intake.config.archive.root;
    let paths: Vec<PathBuf> = names
        .iter()
        .filter_map(|name| archive_path(root, name))
        .filter(|path| path.is_file() || path.is_dir())
        .collect();
    let trash = std::sync::Arc::clone(&state.intake.trash);
    tokio::task::spawn_blocking(move || trash.trash(&paths))
        .await
        .map_err(|error| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &error))?
        .map_err(|error| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &error))
}

/// The path of the recorded file `name` in the archive root, or `None` for a name that is not
/// a single path component.
fn archive_path(root: &FilePath, name: &str) -> Option<PathBuf> {
    let mut components = FilePath::new(name).components();
    match (components.next(), components.next()) {
        (Some(Component::Normal(name)), None) => Some(root.join(name)),
        _ => None,
    }
}

/// A ZIP archive of the files of the folder at `path`, each stored under the folder's name, as
/// an attachment named after the folder. The archive is written on a blocking thread as the body
/// is sent, without a file on disk; a failure while it is written ends the body early.
fn zip_response(path: PathBuf) -> Response {
    let name = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let (writer, reader) = simplex::new(ZIP_BUFFER);
    let writer = SyncIoBridge::new(writer);
    let zipped = name.clone();
    tokio::task::spawn_blocking(move || {
        if let Err(error) = write_zip(&path, &zipped, writer) {
            tracing::warn!(path = %path.display(), %error, "the ZIP archive of a folder ended early");
        }
    });
    let headers = [
        (
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/zip"),
        ),
        (
            header::CONTENT_DISPOSITION,
            attachment(&format!("{name}.zip")),
        ),
    ];
    (headers, Body::from_stream(ReaderStream::new(reader))).into_response()
}

/// Writes a ZIP archive of the folder's files to `out`, each stored without compression under
/// `name/` and its relative path.
fn write_zip(folder: &FilePath, name: &str, out: impl Write) -> io::Result<()> {
    let mut zip = ZipWriter::new_stream(out);
    for file in folder::files(folder)? {
        let size = std::fs::metadata(&file.path)?.len();
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Stored)
            .large_file(size > u64::from(u32::MAX));
        zip.start_file(format!("{name}/{}", file.relative), options)
            .map_err(io::Error::other)?;
        io::copy(&mut File::open(&file.path)?, &mut zip)?;
    }
    zip.finish().map_err(io::Error::other)?;
    Ok(())
}

/// An attachment disposition with the file name: an ASCII form for every client, and the UTF-8
/// form of RFC 6266 for the clients that read it.
fn attachment(name: &str) -> HeaderValue {
    let ascii: String = name
        .chars()
        .map(|c| match c {
            ' ' => ' ',
            '"' | '\\' => '_',
            c if c.is_ascii_graphic() => c,
            _ => '_',
        })
        .collect();
    let encoded: String = name
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect();
    HeaderValue::from_str(&format!(
        "attachment; filename=\"{ascii}\"; filename*=UTF-8''{encoded}"
    ))
    .unwrap_or_else(|_| HeaderValue::from_static("attachment"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_zip_stores_each_file_under_the_folder_name() {
        let dir = tempfile::tempdir().unwrap();
        let book = dir.path().join("Homer - Iliad (1990) [b7q2]");
        for (relative, content) in [("01.mp3", "one"), ("CD2/01.mp3", "two")] {
            let path = book.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        }
        let mut bytes = Vec::new();
        write_zip(&book, "Homer - Iliad (1990) [b7q2]", &mut bytes).unwrap();
        let mut archive = zip::ZipArchive::new(io::Cursor::new(bytes)).unwrap();
        let mut entries = Vec::new();
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).unwrap();
            let mut content = String::new();
            io::Read::read_to_string(&mut entry, &mut content).unwrap();
            entries.push((entry.name().unwrap().into_owned(), content));
        }
        assert_eq!(
            entries,
            [
                (
                    "Homer - Iliad (1990) [b7q2]/01.mp3".to_owned(),
                    "one".to_owned()
                ),
                (
                    "Homer - Iliad (1990) [b7q2]/CD2/01.mp3".to_owned(),
                    "two".to_owned()
                ),
            ]
        );
    }

    #[test]
    fn an_attachment_names_the_file_in_ascii_and_in_utf_8() {
        let cases = [
            (
                "Homer - Iliad (1990) [b7q2].epub",
                "attachment; filename=\"Homer - Iliad (1990) [b7q2].epub\"; \
                 filename*=UTF-8''Homer%20-%20Iliad%20%281990%29%20%5Bb7q2%5D.epub",
            ),
            (
                "Snorri - \"Edda\" \\ Ærø.pdf",
                "attachment; filename=\"Snorri - _Edda_ _ _r_.pdf\"; \
                 filename*=UTF-8''Snorri%20-%20%22Edda%22%20%5C%20%C3%86r%C3%B8.pdf",
            ),
        ];
        for (name, expected) in cases {
            assert_eq!(attachment(name), expected, "{name}");
        }
    }
}
