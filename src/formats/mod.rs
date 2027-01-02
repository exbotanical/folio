//! Book file formats behind one trait: detection by extension and magic bytes, or of a folder by
//! its files, embedded metadata, text of chosen pages or documents, and the archive copy with
//! metadata written into it, which is kept only after it reads back.

pub mod audiobook;
pub mod digest;
pub mod epub;
pub mod folder;
pub mod pdf;
mod replace;

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::core::model::edition::{Identifier, IdentifierScheme, Series};
use crate::core::model::role::Role;
use crate::core::xml::XmlError;

/// The count of leading bytes that detection reads. PDF allows its header anywhere in the
/// first 1,024 bytes.
const HEAD_LENGTH: u64 = 1024;

/// A person or body named in a file's metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Creator {
    pub name: String,
    pub role: Option<Role>,
    /// The sort form, such as `Spengler, Oswald`.
    pub file_as: Option<String>,
}

/// The metadata embedded in a book file or in the tags of an audiobook's audio files, and the
/// values a write embeds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Metadata {
    pub title: Option<String>,
    pub subtitle: Option<String>,
    /// The creators and contributors in the order the file lists them.
    pub creators: Vec<Creator>,
    pub language: Option<String>,
    pub publisher: Option<String>,
    /// The publication date as the file states it, such as `1991` or `1991-05-01`.
    pub date: Option<String>,
    /// The recognised identifiers; every ISBN is normalized to 13 digits.
    pub identifiers: Vec<Identifier>,
    pub series: Option<Series>,
    pub subjects: Vec<String>,
    /// The genre that the tags of an audio file name; the book formats carry none.
    pub genre: Option<String>,
}

/// The sections whose text an extraction returns: the first `first` and the last `last`
/// pages of a PDF or spine documents of an EPUB, each once and in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sections {
    pub first: usize,
    pub last: usize,
}

impl Sections {
    /// The zero-based indexes of the selected sections among `count`.
    #[must_use]
    pub fn indexes(self, count: usize) -> Vec<usize> {
        let back = count.saturating_sub(self.last).max(self.first.min(count));
        (0..self.first.min(count)).chain(back..count).collect()
    }
}

/// Why metadata is not written into a file, which is then filed with its bytes unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum WriteBlock {
    /// The file carries a digital signature, which a rewrite would invalidate.
    Signed,
    /// The file is encrypted, which a rewrite cannot preserve.
    Encrypted,
}

/// A file that cannot be read or written as its format.
#[derive(Debug, thiserror::Error)]
pub enum FormatError {
    #[error("accessing {path}")]
    Io { path: PathBuf, source: io::Error },

    #[error("reading the ZIP container")]
    Zip(#[from] zip::result::ZipError),

    #[error("parsing the XML of {part}")]
    Xml { part: String, source: XmlError },

    #[error("reading the PDF")]
    Pdf(#[from] lopdf::Error),

    #[error("the file is malformed: {reason}")]
    Malformed { reason: &'static str },

    #[error("the PDF is encrypted")]
    Encrypted,

    #[error("the PDF is digitally signed")]
    Signed,

    #[error("reading the audio file {path}")]
    Audio {
        path: PathBuf,
        source: lofty::error::FileParseError,
    },

    #[error("writing the tags of the audio file {path}")]
    AudioTags {
        path: PathBuf,
        source: lofty::error::FileEncodingError,
    },
}

impl FormatError {
    fn io(path: &Path) -> impl FnOnce(io::Error) -> Self {
        move |source| Self::Io {
            path: path.to_owned(),
            source,
        }
    }

    fn xml(part: &str) -> impl FnOnce(XmlError) -> Self {
        move |source| Self::Xml {
            part: part.to_owned(),
            source,
        }
    }
}

/// A format of the archive's file items: a book file format, or audiobooks, whose items are
/// folders of audio files.
pub trait Format: Send + Sync {
    /// The name that `item_files.format` stores, such as `epub`.
    fn name(&self) -> &'static str;

    /// The lowercase file extensions of the format.
    fn extensions(&self) -> &'static [&'static str];

    /// Whether the leading bytes of a file carry the format's signature.
    fn has_magic(&self, head: &[u8]) -> bool;

    /// Reads the embedded metadata.
    ///
    /// # Errors
    ///
    /// Returns [`FormatError`] when the file cannot be read or is malformed.
    fn read(&self, path: &Path) -> Result<Metadata, FormatError>;

    /// Returns the text of each selected section.
    ///
    /// # Errors
    ///
    /// Returns [`FormatError`] when the file cannot be read or is malformed.
    fn text(&self, path: &Path, sections: Sections) -> Result<Vec<String>, FormatError>;

    /// The front and back sections whose text the ISBN search reads.
    fn isbn_sections(&self) -> Sections;

    /// Why a write must leave the file unchanged, or `None` when it may embed metadata.
    ///
    /// # Errors
    ///
    /// Returns [`FormatError`] when the file cannot be read or is malformed.
    fn write_block(&self, path: &Path) -> Result<Option<WriteBlock>, FormatError>;

    /// Whether the folder at `path` is an item of the format. Only a format whose items are
    /// folders accepts one.
    ///
    /// # Errors
    ///
    /// Returns [`FormatError::Io`] when the folder cannot be read.
    fn accepts_folder(&self, _path: &Path) -> Result<bool, FormatError> {
        Ok(false)
    }

    /// The extension of an archived item's name, or `None` for an item that is a folder.
    fn archive_extension(&self) -> Option<&'static str> {
        self.extensions().first().copied()
    }

    /// Writes the archive copy of the item at `source` to `staged`, which does not exist yet:
    /// with `metadata` written into it, or with its bytes unchanged without it. The copy is
    /// checked to read back. A failure can leave a partial copy at `staged`, which the caller
    /// removes.
    ///
    /// # Errors
    ///
    /// Returns [`FormatError`] when the source cannot be read, or the copy cannot be written or
    /// read back.
    fn stage(
        &self,
        source: &Path,
        metadata: Option<&Metadata>,
        staged: &Path,
    ) -> Result<(), FormatError>;
}

/// A format whose items are single files that metadata is encoded into.
pub trait Encode: Format {
    /// Writes a copy of the file at `source` with `metadata` embedded to `target`.
    ///
    /// # Errors
    ///
    /// Returns [`FormatError`] when the source cannot be read or the copy cannot be written.
    fn encode(
        &self,
        source: &Path,
        metadata: &Metadata,
        target: &mut File,
    ) -> Result<(), FormatError>;

    /// Embeds `metadata` in the file at `path`. The new file is written beside it and renamed
    /// over it only after it is complete and reads back, so a failure leaves the file unchanged.
    ///
    /// # Errors
    ///
    /// Returns [`FormatError`] when the file cannot be read, written, or read back.
    fn write(&self, path: &Path, metadata: &Metadata) -> Result<(), FormatError> {
        replace::replace(
            path,
            |target| self.encode(path, metadata, target),
            |written| self.read(written).map(drop),
        )
    }
}

/// The archive copy of a single file, as [`Format::stage`] describes it: encoded with
/// `metadata`, or copied byte for byte without it, with the source's permissions.
fn stage_file(
    format: &impl Encode,
    source: &Path,
    metadata: Option<&Metadata>,
    staged: &Path,
) -> Result<(), FormatError> {
    let permissions = fs::metadata(source)
        .map_err(FormatError::io(source))?
        .permissions();
    let mut target = File::create_new(staged).map_err(FormatError::io(staged))?;
    match metadata {
        Some(metadata) => format.encode(source, metadata, &mut target)?,
        None => File::open(source)
            .and_then(|mut file| io::copy(&mut file, &mut target))
            .map(drop)
            .map_err(FormatError::io(source))?,
    }
    target
        .sync_all()
        .and_then(|()| fs::set_permissions(staged, permissions))
        .map_err(FormatError::io(staged))?;
    format.read(staged).map(drop)
}

/// The supported formats, which detection chooses among.
#[derive(Clone)]
pub struct Registry {
    formats: Vec<&'static dyn Format>,
}

impl Default for Registry {
    fn default() -> Self {
        Self {
            formats: vec![&epub::Epub, &pdf::Pdf, &audiobook::Audiobook],
        }
    }
}

impl Registry {
    /// The format whose extension the path has and whose signature the file starts with, or
    /// for a folder the format that accepts it; `None` when no format does.
    ///
    /// # Errors
    ///
    /// Returns [`FormatError::Io`] when the file or folder cannot be read.
    pub fn detect(&self, path: &Path) -> Result<Option<&'static dyn Format>, FormatError> {
        if fs::metadata(path).map_err(FormatError::io(path))?.is_dir() {
            for format in &self.formats {
                if format.accepts_folder(path)? {
                    return Ok(Some(*format));
                }
            }
            return Ok(None);
        }
        let Some(extension) = path
            .extension()
            .and_then(|extension| extension.to_str())
            .map(str::to_ascii_lowercase)
        else {
            return Ok(None);
        };
        let mut head = Vec::new();
        File::open(path)
            .and_then(|file| file.take(HEAD_LENGTH).read_to_end(&mut head))
            .map_err(FormatError::io(path))?;
        Ok(self.formats.iter().copied().find(|format| {
            format.extensions().contains(&extension.as_str()) && format.has_magic(&head)
        }))
    }
}

/// Recognises an identifier written as a URN (`urn:isbn:…`), a scheme prefix (`doi:…`), a value
/// with a scheme named beside it, or a bare ISBN.
fn parse_identifier(value: &str, scheme: Option<&str>) -> Option<Identifier> {
    let value = value.trim();
    let unprefixed = strip_prefix_ignore_case(value, "urn:").unwrap_or(value);
    let (scheme, value) = match unprefixed.split_once(':') {
        Some((prefix, rest)) if identifier_scheme(prefix).is_some() => (Some(prefix), rest),
        _ => (scheme, unprefixed),
    };
    let scheme = scheme.and_then(identifier_scheme);
    let value = value.trim();
    match scheme {
        Some(IdentifierScheme::Isbn13 | IdentifierScheme::Isbn10) | None => {
            crate::core::isbn::normalize(value)
                .ok()
                .map(|isbn| Identifier {
                    scheme: IdentifierScheme::Isbn13,
                    value: isbn,
                })
        }
        Some(scheme) => (!value.is_empty()).then(|| Identifier {
            scheme,
            value: value.to_owned(),
        }),
    }
}

/// The form `parse_identifier` reads back: `urn:isbn:` and `urn:issn:` for the schemes with a
/// registered URN namespace, and `<scheme>:` for the others.
pub(crate) fn format_identifier(identifier: &Identifier) -> String {
    let prefix = match identifier.scheme {
        IdentifierScheme::Isbn13 | IdentifierScheme::Isbn10 => "urn:isbn",
        IdentifierScheme::Issn => "urn:issn",
        IdentifierScheme::Lccn => "lccn",
        IdentifierScheme::Oclc => "oclc",
        IdentifierScheme::Olid => "olid",
        IdentifierScheme::Doi => "doi",
        IdentifierScheme::Asin => "asin",
    };
    format!("{prefix}:{}", identifier.value)
}

fn identifier_scheme(name: &str) -> Option<IdentifierScheme> {
    match name.trim().to_ascii_lowercase().as_str() {
        "isbn" => Some(IdentifierScheme::Isbn13),
        "issn" => Some(IdentifierScheme::Issn),
        "lccn" => Some(IdentifierScheme::Lccn),
        "oclc" => Some(IdentifierScheme::Oclc),
        "olid" => Some(IdentifierScheme::Olid),
        "doi" => Some(IdentifierScheme::Doi),
        "asin" => Some(IdentifierScheme::Asin),
        _ => None,
    }
}

fn strip_prefix_ignore_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    text.get(..prefix.len())
        .filter(|head| head.eq_ignore_ascii_case(prefix))
        .map(|_| &text[prefix.len()..])
}

/// Returns the trimmed text, or `None` when it is empty.
fn non_empty(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_select_the_front_and_back_once_in_order() {
        let sections = |first, last| Sections { first, last };
        let cases: [(Sections, usize, &[usize]); 6] = [
            (
                sections(10, 5),
                100,
                &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 95, 96, 97, 98, 99],
            ),
            (sections(10, 5), 12, &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]),
            (sections(10, 5), 3, &[0, 1, 2]),
            (sections(1, 1), 1, &[0]),
            (sections(1, 1), 0, &[]),
            (sections(0, 2), 5, &[3, 4]),
        ];
        for (sections, count, expected) in cases {
            assert_eq!(sections.indexes(count), expected, "{sections:?} of {count}");
        }
    }

    #[test]
    fn identifiers_are_recognised_in_each_written_form() {
        let identifier = |scheme, value: &str| {
            Some(Identifier {
                scheme,
                value: value.to_owned(),
            })
        };
        let isbn = identifier(IdentifierScheme::Isbn13, "9780195066340");
        let cases = [
            ("urn:isbn:9780195066340", None, isbn.clone()),
            ("URN:ISBN:0-19-506634-0", None, isbn.clone()),
            ("isbn:978-0-19-506634-0", None, isbn.clone()),
            ("0195066340", Some("ISBN"), isbn.clone()),
            ("9780195066340", None, isbn),
            ("urn:isbn:9780195066341", None, None),
            ("urn:uuid:0b0c3b9e-6c1c-4b7e-9b8e-3d5b0e1f2a3c", None, None),
            (
                "doi:10.1000/182",
                None,
                identifier(IdentifierScheme::Doi, "10.1000/182"),
            ),
            (
                "10.1000/182",
                Some("DOI"),
                identifier(IdentifierScheme::Doi, "10.1000/182"),
            ),
            (
                "urn:issn:0317-8471",
                None,
                identifier(IdentifierScheme::Issn, "0317-8471"),
            ),
            (
                "lccn:90041662",
                None,
                identifier(IdentifierScheme::Lccn, "90041662"),
            ),
            ("doi:", None, None),
        ];
        for (value, scheme, expected) in cases {
            assert_eq!(parse_identifier(value, scheme), expected, "{value}");
        }
    }

    #[test]
    fn written_identifiers_read_back() {
        for (scheme, value) in [
            (IdentifierScheme::Isbn13, "9780195066340"),
            (IdentifierScheme::Issn, "0317-8471"),
            (IdentifierScheme::Lccn, "90041662"),
            (IdentifierScheme::Oclc, "21975268"),
            (IdentifierScheme::Olid, "OL1881063M"),
            (IdentifierScheme::Doi, "10.1000/182"),
            (IdentifierScheme::Asin, "B002V0QK4C"),
        ] {
            let identifier = Identifier {
                scheme,
                value: value.to_owned(),
            };
            assert_eq!(
                parse_identifier(&format_identifier(&identifier), None),
                Some(identifier)
            );
        }
    }

    #[test]
    fn detect_requires_the_extension_and_the_signature() {
        let dir = tempfile::tempdir().unwrap();
        let registry = Registry::default();
        let pdf = b"%PDF-1.7\n".to_vec();
        let zip = b"PK\x03\x04rest".to_vec();
        let mp4 = b"\0\0\0\x20ftypM4B \0\0\x02\0".to_vec();
        let cases: [(&str, &[u8], Option<&str>); 11] = [
            ("a.pdf", &pdf, Some("pdf")),
            ("b.PDF", &pdf, Some("pdf")),
            ("c.epub", &zip, Some("epub")),
            ("d.pdf", &zip, None),
            ("e.epub", &pdf, None),
            ("f.cbz", &zip, None),
            ("g", &pdf, None),
            ("h.m4b", &mp4, Some("audiobook")),
            ("i.M4B", &mp4, Some("audiobook")),
            ("j.m4b", &zip, None),
            ("k.m4a", &mp4, None),
        ];
        for (name, content, expected) in cases {
            let path = dir.path().join(name);
            std::fs::write(&path, content).unwrap();
            let detected = registry.detect(&path).unwrap().map(Format::name);
            assert_eq!(detected, expected, "{name}");
        }
        let mut leading = vec![b' '; 900];
        leading.extend_from_slice(&pdf);
        let path = dir.path().join("leading.pdf");
        std::fs::write(&path, leading).unwrap();
        assert_eq!(
            registry.detect(&path).unwrap().map(Format::name),
            Some("pdf")
        );
        assert!(matches!(
            registry.detect(&dir.path().join("missing.pdf")),
            Err(FormatError::Io { .. })
        ));
    }
}
