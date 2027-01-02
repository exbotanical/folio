//! EPUB: the OCF ZIP container, its package document, and the XHTML documents of its spine.

mod content;
mod opf;

use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use super::{Encode, Format, FormatError, Metadata, Sections, WriteBlock, stage_file};
use crate::core::xml;

const MIMETYPE_ENTRY: &str = "mimetype";
const MIMETYPE: &str = "application/epub+zip";
const CONTAINER_ENTRY: &str = "META-INF/container.xml";
const CONTAINER_NAMESPACE: &str = "urn:oasis:names:tc:opendocument:xmlns:container";
const PACKAGE_MEDIA_TYPE: &str = "application/oebps-package+xml";

/// The signature of a ZIP local file header, which every EPUB starts with.
const ZIP_MAGIC: &[u8] = b"PK\x03\x04";

pub struct Epub;

impl Format for Epub {
    fn name(&self) -> &'static str {
        "epub"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["epub"]
    }

    fn has_magic(&self, head: &[u8]) -> bool {
        head.starts_with(ZIP_MAGIC)
    }

    fn read(&self, path: &Path) -> Result<Metadata, FormatError> {
        let mut archive = open(path)?;
        let package = package(&mut archive)?;
        opf::read(&package.text)
    }

    fn text(&self, path: &Path, sections: Sections) -> Result<Vec<String>, FormatError> {
        let mut archive = open(path)?;
        let package = package(&mut archive)?;
        let spine = opf::spine(&package.text)?;
        sections
            .indexes(spine.len())
            .into_iter()
            .map(|index| {
                let entry = resolve(&package.path, &spine[index]);
                let document = entry_text(&mut archive, &entry)?;
                content::text(&document).map_err(FormatError::xml(&entry))
            })
            .collect()
    }

    fn isbn_sections(&self) -> Sections {
        Sections { first: 1, last: 1 }
    }

    fn write_block(&self, _path: &Path) -> Result<Option<WriteBlock>, FormatError> {
        Ok(None)
    }

    fn stage(
        &self,
        source: &Path,
        metadata: Option<&Metadata>,
        staged: &Path,
    ) -> Result<(), FormatError> {
        stage_file(self, source, metadata, staged)
    }
}

impl Encode for Epub {
    fn encode(
        &self,
        source: &Path,
        metadata: &Metadata,
        target: &mut File,
    ) -> Result<(), FormatError> {
        let mut archive = open(source)?;
        let package = package(&mut archive)?;
        let modified = OffsetDateTime::now_utc()
            .replace_nanosecond(0)
            .ok()
            .and_then(|now| now.format(&Rfc3339).ok())
            .unwrap_or_default();
        let rewritten = opf::write(&package.text, metadata, &modified)?;
        repackage(&mut archive, &package.path, &rewritten, target)
    }
}

/// The package document: its path in the container and its text.
struct Package {
    path: String,
    text: String,
}

fn open(path: &Path) -> Result<ZipArchive<File>, FormatError> {
    let file = File::open(path).map_err(FormatError::io(path))?;
    Ok(ZipArchive::new(file)?)
}

/// Reads the package document that the first rootfile of `META-INF/container.xml` names.
fn package(archive: &mut ZipArchive<File>) -> Result<Package, FormatError> {
    let container = entry_text(archive, CONTAINER_ENTRY)?;
    let root = xml::parse(&container).map_err(FormatError::xml(CONTAINER_ENTRY))?;
    let path = root
        .descendants()
        .into_iter()
        .filter(|element| element.is(CONTAINER_NAMESPACE, "rootfile"))
        .find(|rootfile| {
            rootfile
                .attribute(None, "media-type")
                .is_none_or(|media_type| media_type == PACKAGE_MEDIA_TYPE)
        })
        .and_then(|rootfile| rootfile.attribute(None, "full-path"))
        .ok_or(FormatError::Malformed {
            reason: "the container names no package document",
        })?
        .to_owned();
    let text = entry_text(archive, &path)?;
    Ok(Package { path, text })
}

fn entry_text(archive: &mut ZipArchive<File>, name: &str) -> Result<String, FormatError> {
    let mut text = String::new();
    archive
        .by_name(name)?
        .read_to_string(&mut text)
        .map_err(FormatError::io(Path::new(name)))?;
    Ok(text)
}

/// Resolves a manifest `href` against the directory of the package document: it removes the
/// percent-encoding and the `.` and `..` segments.
fn resolve(package_path: &str, href: &str) -> String {
    let href = href.split(['#', '?']).next().unwrap_or_default();
    let directory = package_path
        .rsplit_once('/')
        .map_or("", |(directory, _)| directory);
    let mut segments: Vec<String> = directory
        .split('/')
        .filter(|segment| !segment.is_empty())
        .map(str::to_owned)
        .collect();
    for segment in percent_decode(href).split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            segment => segments.push(segment.to_owned()),
        }
    }
    segments.join("/")
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let escape = bytes
            .get(index + 1..index + 3)
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match (bytes[index], escape) {
            (b'%', Some(byte)) => {
                decoded.push(byte);
                index += 3;
            }
            (byte, _) => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// Copies every entry of the container to `target` with the package document replaced: the
/// `mimetype` entry first and stored uncompressed, the package deflated, and every other entry
/// copied with its original compression.
fn repackage(
    archive: &mut ZipArchive<File>,
    package_path: &str,
    package: &str,
    target: &mut File,
) -> Result<(), FormatError> {
    let mut writer = ZipWriter::new(target);
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    writer.start_file(MIMETYPE_ENTRY, stored)?;
    writer
        .write_all(MIMETYPE.as_bytes())
        .map_err(FormatError::io(Path::new(MIMETYPE_ENTRY)))?;
    for index in 0..archive.len() {
        let entry = archive.by_index_raw(index)?;
        let name = entry.name()?.into_owned();
        if name == MIMETYPE_ENTRY {
            continue;
        }
        if name == package_path {
            drop(entry);
            writer.start_file(name, deflated)?;
            writer
                .write_all(package.as_bytes())
                .map_err(FormatError::io(Path::new(package_path)))?;
        } else {
            writer.raw_copy_file(entry)?;
        }
    }
    writer.finish()?;
    Ok(())
}

#[cfg(test)]
pub(crate) mod testing {
    use std::fmt::Write as _;
    use std::io::Write;
    use std::path::Path;

    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    pub const CONTAINER: &str = r#"<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#;

    /// Writes an EPUB with the given container entries after `mimetype`, each deflated.
    pub fn write_epub(path: &Path, entries: &[(&str, &str)]) {
        let mut writer = ZipWriter::new(std::fs::File::create(path).unwrap());
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        writer.start_file("mimetype", stored).unwrap();
        writer.write_all(b"application/epub+zip").unwrap();
        for (name, content) in entries {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(content.as_bytes()).unwrap();
        }
        writer.finish().unwrap();
    }

    /// A package document with `metadata` as the content of its metadata element and a spine
    /// of the given chapter files.
    pub fn package(metadata: &str, chapters: &[&str]) -> String {
        let mut manifest = String::new();
        let mut spine = String::new();
        for (index, href) in chapters.iter().enumerate() {
            let _ = write!(
                manifest,
                r#"<item id="c{index}" href="{href}" media-type="application/xhtml+xml"/>"#
            );
            let _ = write!(spine, r#"<itemref idref="c{index}"/>"#);
        }
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
{metadata}
  </metadata>
  <manifest>{manifest}</manifest>
  <spine>{spine}</spine>
</package>"#
        )
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::testing::{CONTAINER, package, write_epub};
    use super::*;
    use crate::core::model::edition::{Identifier, IdentifierScheme, Series};
    use crate::core::model::role::Role;
    use crate::formats::Creator;

    fn chapter(body: &str) -> String {
        format!(
            r#"<?xml version="1.0"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>t</title></head><body>{body}</body></html>"#
        )
    }

    fn metadata() -> Metadata {
        Metadata {
            title: Some("The Decline of the West".into()),
            subtitle: Some("An Abridged Edition".into()),
            creators: vec![
                Creator {
                    name: "Oswald Spengler".into(),
                    role: Some(Role::Author),
                    file_as: Some("Spengler, Oswald".into()),
                },
                Creator {
                    name: "Charles Francis Atkinson".into(),
                    role: Some(Role::Translator),
                    file_as: None,
                },
                Creator {
                    name: "Anonymous".into(),
                    role: None,
                    file_as: None,
                },
            ],
            language: Some("en".into()),
            publisher: Some("Oxford University Press".into()),
            date: Some("1991".into()),
            identifiers: vec![
                Identifier {
                    scheme: IdentifierScheme::Isbn13,
                    value: "9780195066340".into(),
                },
                Identifier {
                    scheme: IdentifierScheme::Lccn,
                    value: "90041662".into(),
                },
            ],
            series: Some(Series {
                title: "Oxford Paperbacks".into(),
                number: Some("3".into()),
            }),
            subjects: vec!["Civilization--History".into(), "Philosophy".into()],
            genre: None,
        }
    }

    fn entries(path: &Path) -> Vec<(String, CompressionMethod)> {
        let mut archive = ZipArchive::new(File::open(path).unwrap()).unwrap();
        (0..archive.len())
            .map(|index| {
                let entry = archive.by_index(index).unwrap();
                (entry.name().unwrap().into_owned(), entry.compression())
            })
            .collect()
    }

    #[test]
    fn write_then_read_returns_the_written_metadata_and_keeps_the_other_entries() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("book.epub");
        let opf = package(
            r##"<dc:identifier id="uid">urn:uuid:5d1f7c1e-0f5e-4a55-9d0a-5b7f0c3c2e11</dc:identifier>
    <dc:title>Old title</dc:title>
    <dc:creator id="old">Old Author</dc:creator>
    <meta refines="#old" property="role" scheme="marc:relators">aut</meta>
    <dc:description>Kept description</dc:description>
    <meta name="cover" content="cover-image"/>
    <meta property="dcterms:modified">2020-01-01T00:00:00Z</meta>"##,
            &["ch1.xhtml"],
        );
        let body = chapter("<p>Body</p>");
        write_epub(
            &path,
            &[
                ("META-INF/container.xml", CONTAINER),
                ("OEBPS/content.opf", &opf),
                ("OEBPS/ch1.xhtml", &body),
            ],
        );
        Epub.write(&path, &metadata()).unwrap();

        assert_eq!(Epub.read(&path).unwrap(), metadata());
        assert_eq!(
            entries(&path),
            [
                ("mimetype".to_owned(), CompressionMethod::Stored),
                (
                    "META-INF/container.xml".to_owned(),
                    CompressionMethod::Deflated
                ),
                ("OEBPS/content.opf".to_owned(), CompressionMethod::Deflated),
                ("OEBPS/ch1.xhtml".to_owned(), CompressionMethod::Deflated),
            ]
        );
        let mut archive = ZipArchive::new(File::open(&path).unwrap()).unwrap();
        let mut written = String::new();
        archive
            .by_name("OEBPS/content.opf")
            .unwrap()
            .read_to_string(&mut written)
            .unwrap();
        let kept = [
            "urn:uuid:5d1f7c1e-0f5e-4a55-9d0a-5b7f0c3c2e11",
            "Kept description",
            r#"<meta name="cover" content="cover-image"/>"#,
            "<manifest>",
        ];
        let dropped = ["Old title", "Old Author", "2020-01-01"];
        assert_eq!(
            (
                kept.map(|text| written.contains(text)),
                dropped.map(|text| written.contains(text)),
            ),
            ([true; 4], [false; 3])
        );
        assert_eq!(
            Epub.text(&path, Sections { first: 1, last: 1 }).unwrap(),
            ["Body\n"]
        );
    }

    #[test]
    fn the_mimetype_entry_is_first_and_stored_after_a_write() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("book.epub");
        let opf = package("<dc:title>T</dc:title>", &[]);
        let mut writer = ZipWriter::new(File::create(&path).unwrap());
        for (name, content) in [
            ("META-INF/container.xml", CONTAINER),
            ("OEBPS/content.opf", opf.as_str()),
            ("mimetype", MIMETYPE),
        ] {
            writer
                .start_file(name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(content.as_bytes()).unwrap();
        }
        writer.finish().unwrap();

        Epub.write(&path, &Metadata::default()).unwrap();
        let mut archive = ZipArchive::new(File::open(&path).unwrap()).unwrap();
        let count = archive.len();
        let mut mimetype = String::new();
        let mut first = archive.by_index(0).unwrap();
        let header = (first.name().unwrap().into_owned(), first.compression());
        first.read_to_string(&mut mimetype).unwrap();
        assert_eq!(
            (header, mimetype, count),
            (
                ("mimetype".to_owned(), CompressionMethod::Stored),
                MIMETYPE.to_owned(),
                3
            )
        );
    }

    #[test]
    fn text_returns_the_first_and_last_spine_documents() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("book.epub");
        let opf = package(
            "<dc:title>T</dc:title>",
            &["a.xhtml", "b%20c.xhtml", "../d.xhtml"],
        );
        let first = chapter("<p>ISBN 978-0-19-506634-0</p>");
        let middle = chapter("<p>middle</p>");
        let last = chapter("<div>Printed <span>in</span> 1991</div>");
        write_epub(
            &path,
            &[
                ("META-INF/container.xml", CONTAINER),
                ("OEBPS/content.opf", &opf),
                ("OEBPS/a.xhtml", &first),
                ("OEBPS/b c.xhtml", &middle),
                ("d.xhtml", &last),
            ],
        );
        assert_eq!(
            Epub.text(&path, Epub.isbn_sections()).unwrap(),
            ["ISBN 978-0-19-506634-0\n", "Printed in 1991\n"]
        );
    }

    #[test]
    fn malformed_containers_are_errors() {
        let dir = tempfile::tempdir().unwrap();
        let no_rootfile = r#"<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles/></container>"#;
        let opf = package("<dc:title>T</dc:title>", &["missing.xhtml"]);
        let cases: [(&str, Vec<(&str, &str)>); 4] = [
            ("no-container", vec![("OEBPS/content.opf", &opf)]),
            ("no-rootfile", vec![("META-INF/container.xml", no_rootfile)]),
            (
                "bad-xml",
                vec![
                    ("META-INF/container.xml", CONTAINER),
                    ("OEBPS/content.opf", "<package>"),
                ],
            ),
            ("no-package", vec![("META-INF/container.xml", CONTAINER)]),
        ];
        for (name, entries) in cases {
            let path = dir.path().join(format!("{name}.epub"));
            write_epub(&path, &entries);
            assert!(Epub.read(&path).is_err(), "{name}");
            assert!(Epub.write(&path, &Metadata::default()).is_err(), "{name}");
        }
        let not_zip = dir.path().join("not-zip.epub");
        std::fs::write(&not_zip, "PK\x03\x04 truncated").unwrap();
        assert!(matches!(Epub.read(&not_zip), Err(FormatError::Zip(_))));
        let missing_chapter = dir.path().join("missing-chapter.epub");
        write_epub(
            &missing_chapter,
            &[
                ("META-INF/container.xml", CONTAINER),
                ("OEBPS/content.opf", &opf),
            ],
        );
        assert!(Epub.text(&missing_chapter, Epub.isbn_sections()).is_err());
    }

    #[test]
    fn resolve_joins_hrefs_to_the_package_directory() {
        let cases = [
            (
                "OEBPS/content.opf",
                "Text/ch%201.xhtml#p1",
                "OEBPS/Text/ch 1.xhtml",
            ),
            ("OEBPS/content.opf", "../cover.xhtml", "cover.xhtml"),
            ("content.opf", "./a.xhtml", "a.xhtml"),
            ("a/b/content.opf", "../../x/%zz.xhtml", "x/%zz.xhtml"),
        ];
        for (package_path, href, expected) in cases {
            assert_eq!(resolve(package_path, href), expected, "{href}");
        }
    }
}
