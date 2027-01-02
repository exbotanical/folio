//! PDF: the document information dictionary (`/Info`), the XMP metadata stream of the
//! catalog, and the text of pages.
//!
//! A PDF has no subtitle field, so a write stores `title: subtitle` as the title and a read
//! splits a title at its first `: `.

mod xmp;

use std::fs::File;
use std::path::Path;

use lopdf::{
    Dictionary, Document, Object, ObjectId, Stream, decode_text_string, dictionary, text_string,
};

use super::{
    Creator, Encode, Format, FormatError, Metadata, Sections, WriteBlock, non_empty, stage_file,
};
use crate::core::model::role::Role;

const MAGIC: &[u8] = b"%PDF-";
const SUBTITLE_SEPARATOR: &str = ": ";
/// The separator of names in `/Author` and of terms in `/Keywords` as written.
const LIST_SEPARATOR: &str = "; ";

pub struct Pdf;

impl Format for Pdf {
    fn name(&self) -> &'static str {
        "pdf"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["pdf"]
    }

    fn has_magic(&self, head: &[u8]) -> bool {
        head.windows(MAGIC.len()).any(|window| window == MAGIC)
    }

    /// Reads XMP first, as PDF.js does, and fills each value XMP lacks from `/Info`. A packet
    /// that is not well-formed XML is read as empty, so `/Info` supplies every value.
    fn read(&self, path: &Path) -> Result<Metadata, FormatError> {
        let document = load(path)?;
        let info = Info::read(&document);
        let mut metadata = xmp_packet(&document)
            .and_then(|packet| xmp::read(&packet).ok())
            .unwrap_or_default();
        let title = metadata.title.take().or(info.title);
        (metadata.title, metadata.subtitle) = split_title(title);
        if metadata.creators.is_empty() {
            metadata.creators = info.authors.into_iter().map(author).collect();
        }
        if metadata.subjects.is_empty() {
            metadata.subjects = info.keywords;
        }
        if metadata.language.is_none() {
            metadata.language = catalog_language(&document);
        }
        Ok(metadata)
    }

    fn text(&self, path: &Path, sections: Sections) -> Result<Vec<String>, FormatError> {
        let document = load(path)?;
        let pages: Vec<u32> = document.get_pages().into_keys().collect();
        sections
            .indexes(pages.len())
            .into_iter()
            .map(|index| Ok(document.extract_text(&[pages[index]])?))
            .collect()
    }

    fn isbn_sections(&self) -> Sections {
        Sections { first: 10, last: 5 }
    }

    fn write_block(&self, path: &Path) -> Result<Option<WriteBlock>, FormatError> {
        let document = load(path)?;
        if document.was_encrypted() {
            return Ok(Some(WriteBlock::Encrypted));
        }
        Ok(is_signed(&document).then_some(WriteBlock::Signed))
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

impl Encode for Pdf {
    /// Writes `/Info` and the XMP packet with the same values, keeping the XMP properties that
    /// folio does not own, then rewrites the whole file.
    fn encode(
        &self,
        source: &Path,
        metadata: &Metadata,
        target: &mut File,
    ) -> Result<(), FormatError> {
        let mut document = load(source)?;
        if document.was_encrypted() {
            return Err(FormatError::Encrypted);
        }
        if is_signed(&document) {
            return Err(FormatError::Signed);
        }
        let title = joined_title(metadata);
        write_info(&mut document, title.as_deref(), metadata)?;
        let packet = xmp::write(xmp_packet(&document).as_deref(), title.as_deref(), metadata);
        write_xmp(&mut document, &packet)?;
        document.save_to(target).map_err(FormatError::io(source))?;
        Ok(())
    }
}

/// The values of `/Info` that metadata uses.
#[derive(Debug, Default, PartialEq, Eq)]
struct Info {
    title: Option<String>,
    authors: Vec<String>,
    keywords: Vec<String>,
}

impl Info {
    fn read(document: &Document) -> Self {
        let Some(info) = info_dictionary(document) else {
            return Self::default();
        };
        let text = |key: &[u8]| {
            info.get(key)
                .ok()
                .and_then(|value| decode_text_string(value).ok())
                .as_deref()
                .and_then(non_empty)
        };
        Self {
            title: text(b"Title"),
            authors: split_list(text(b"Author").as_deref(), &[";", " & "]),
            keywords: split_list(text(b"Keywords").as_deref(), &[";"]),
        }
    }
}

fn load(path: &Path) -> Result<Document, FormatError> {
    let bytes = std::fs::read(path).map_err(FormatError::io(path))?;
    Ok(Document::load_mem(&bytes)?)
}

fn info_dictionary(document: &Document) -> Option<&Dictionary> {
    match document.trailer.get(b"Info").ok()? {
        Object::Reference(id) => document.get_dictionary(*id).ok(),
        Object::Dictionary(dictionary) => Some(dictionary),
        _ => None,
    }
}

/// The decoded content of the catalog's `/Metadata` stream.
fn xmp_packet(document: &Document) -> Option<String> {
    let id = document
        .catalog()
        .ok()?
        .get(b"Metadata")
        .ok()?
        .as_reference()
        .ok()?;
    let stream = document.get_object(id).ok()?.as_stream().ok()?;
    let content = stream
        .decompressed_content()
        .unwrap_or_else(|_| stream.content.clone());
    String::from_utf8(content).ok()
}

/// Whether the document has a signature dictionary, which a signature field's value or a
/// document timestamp is: a dictionary with the `/ByteRange` that the signature covers.
fn is_signed(document: &Document) -> bool {
    document.objects.values().any(|object| {
        let dictionary = match object {
            Object::Dictionary(dictionary) => dictionary,
            Object::Stream(stream) => &stream.dict,
            _ => return false,
        };
        dictionary
            .get(b"ByteRange")
            .is_ok_and(|range| range.as_array().is_ok())
    })
}

fn catalog_language(document: &Document) -> Option<String> {
    let language = document.catalog().ok()?.get(b"Lang").ok()?;
    decode_text_string(language)
        .ok()
        .as_deref()
        .and_then(non_empty)
}

fn author(name: String) -> Creator {
    Creator {
        name,
        role: Some(Role::Author),
        file_as: None,
    }
}

fn split_list(text: Option<&str>, separators: &[&str]) -> Vec<String> {
    let Some(text) = text else {
        return Vec::new();
    };
    let mut parts = vec![text.to_owned()];
    for separator in separators {
        parts = parts
            .iter()
            .flat_map(|part| part.split(separator))
            .map(str::to_owned)
            .collect();
    }
    parts.iter().filter_map(|part| non_empty(part)).collect()
}

fn split_title(title: Option<String>) -> (Option<String>, Option<String>) {
    let Some(title) = title else {
        return (None, None);
    };
    match title.split_once(SUBTITLE_SEPARATOR) {
        Some((main, subtitle)) => (non_empty(main), non_empty(subtitle)),
        None => (Some(title), None),
    }
}

fn joined_title(metadata: &Metadata) -> Option<String> {
    match (&metadata.title, &metadata.subtitle) {
        (Some(title), Some(subtitle)) => Some(format!("{title}{SUBTITLE_SEPARATOR}{subtitle}")),
        (title, subtitle) => title.clone().or_else(|| subtitle.clone()),
    }
}

/// The names that `/Author` and `dc:creator` carry: the authors and the creators without a
/// role, since a PDF has no field for other roles.
fn authors(metadata: &Metadata) -> Vec<&str> {
    metadata
        .creators
        .iter()
        .filter(|creator| matches!(creator.role, None | Some(Role::Author)))
        .map(|creator| creator.name.as_str())
        .collect()
}

/// Sets `/Title`, `/Author`, and `/Keywords`, removing each whose value is empty, and keeps the
/// other entries.
fn write_info(
    document: &mut Document,
    title: Option<&str>,
    metadata: &Metadata,
) -> Result<(), FormatError> {
    let id = info_id(document);
    let info = document.get_dictionary_mut(id)?;
    let keywords = metadata.subjects.join(LIST_SEPARATOR);
    let authors = authors(metadata).join(LIST_SEPARATOR);
    let values: [(&[u8], Option<&str>); 3] = [
        (b"Title", title),
        (b"Author", Some(authors.as_str())),
        (b"Keywords", Some(keywords.as_str())),
    ];
    for (key, value) in values {
        match value.filter(|value| !value.is_empty()) {
            Some(value) => info.set(key, text_string(value)),
            None => {
                info.remove(key);
            }
        }
    }
    Ok(())
}

/// The object ID of the information dictionary, moving an inline dictionary into its own
/// object and creating an empty one when the trailer has none.
fn info_id(document: &mut Document) -> ObjectId {
    let existing = match document.trailer.get(b"Info") {
        Ok(Object::Reference(id)) if document.get_dictionary(*id).is_ok() => return *id,
        Ok(Object::Dictionary(dictionary)) => dictionary.clone(),
        _ => Dictionary::new(),
    };
    let id = document.add_object(existing);
    document.trailer.set("Info", Object::Reference(id));
    id
}

/// Replaces the catalog's metadata stream with an uncompressed XMP packet.
fn write_xmp(document: &mut Document, packet: &str) -> Result<(), FormatError> {
    let stream = Stream::new(
        dictionary! { "Type" => "Metadata", "Subtype" => "XML" },
        packet.as_bytes().to_vec(),
    );
    let existing = document
        .catalog()?
        .get(b"Metadata")
        .and_then(Object::as_reference)
        .ok()
        .filter(|id| {
            document
                .get_object(*id)
                .is_ok_and(|object| object.as_stream().is_ok())
        });
    if let Some(id) = existing {
        document.objects.insert(id, Object::Stream(stream));
    } else {
        let id = document.add_object(stream);
        document
            .catalog_mut()?
            .set("Metadata", Object::Reference(id));
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod testing {
    use std::path::Path;

    use lopdf::content::{Content, Operation};
    use lopdf::{Dictionary, Document, Object, Stream, dictionary};

    /// Writes a PDF with one page per text, the given `/Info` entries, and the given XMP packet.
    pub fn write_pdf(path: &Path, pages: &[&str], info: Option<Dictionary>, xmp: Option<&str>) {
        let mut document = Document::with_version("1.7");
        let pages_id = document.new_object_id();
        let font = document.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Courier",
        });
        let resources = document.add_object(dictionary! { "Font" => dictionary! { "F1" => font } });
        let kids: Vec<Object> = pages
            .iter()
            .map(|text| {
                let content = Content {
                    operations: vec![
                        Operation::new("BT", vec![]),
                        Operation::new("Tf", vec!["F1".into(), 12.into()]),
                        Operation::new("Td", vec![72.into(), 720.into()]),
                        Operation::new("Tj", vec![Object::string_literal(*text)]),
                        Operation::new("ET", vec![]),
                    ],
                };
                let contents =
                    document.add_object(Stream::new(Dictionary::new(), content.encode().unwrap()));
                document
                    .add_object(dictionary! {
                        "Type" => "Page", "Parent" => pages_id, "Contents" => contents,
                    })
                    .into()
            })
            .collect();
        let count = i64::try_from(kids.len()).unwrap();
        document.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages", "Kids" => kids, "Count" => count, "Resources" => resources,
                "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
            }),
        );
        let mut catalog = dictionary! { "Type" => "Catalog", "Pages" => pages_id };
        if let Some(xmp) = xmp {
            let stream = Stream::new(
                dictionary! { "Type" => "Metadata", "Subtype" => "XML" },
                xmp.as_bytes().to_vec(),
            );
            catalog.set("Metadata", document.add_object(stream));
        }
        let catalog = document.add_object(catalog);
        document.trailer.set("Root", catalog);
        if let Some(info) = info {
            let info = document.add_object(info);
            document.trailer.set("Info", info);
        }
        document.save(path).unwrap();
    }

    /// Adds a signature field whose value is a signature dictionary to the PDF at `path`.
    pub fn sign(path: &Path) {
        let mut document = Document::load(path).unwrap();
        let signature = document.add_object(dictionary! {
            "Type" => "Sig",
            "Filter" => "Adobe.PPKLite",
            "SubFilter" => "adbe.pkcs7.detached",
            "ByteRange" => vec![0.into(), 10.into(), 20.into(), 30.into()],
            "Contents" => Object::String(vec![0; 16], lopdf::StringFormat::Hexadecimal),
        });
        let field = document.add_object(dictionary! {
            "FT" => "Sig", "T" => Object::string_literal("Signature1"), "V" => signature,
        });
        let catalog = document.catalog_mut().unwrap();
        catalog.set(
            "AcroForm",
            dictionary! { "Fields" => vec![field.into()], "SigFlags" => 3 },
        );
        document.save(path).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use lopdf::{StringFormat, dictionary};

    use super::testing::write_pdf;
    use super::*;
    use crate::core::model::edition::{Identifier, IdentifierScheme, Series};

    fn metadata() -> Metadata {
        Metadata {
            title: Some("The Decline of the West".into()),
            subtitle: Some("An Abridged Edition".into()),
            creators: vec![
                author("Oswald Spengler".into()),
                author("Ünïcode Name".into()),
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
                number: Some("2".into()),
            }),
            subjects: vec!["Mythology, Norse".into(), "Civilization--History".into()],
            genre: None,
        }
    }

    #[test]
    fn write_then_read_returns_the_written_metadata_in_both_stores() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("book.pdf");
        write_pdf(
            &path,
            &["page one"],
            Some(dictionary! { "Producer" => Object::string_literal("a producer") }),
            Some("<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"/>"),
        );
        Pdf.write(&path, &metadata()).unwrap();

        assert_eq!(Pdf.read(&path).unwrap(), metadata());
        let document = load(&path).unwrap();
        let info = Info::read(&document);
        let producer = info_dictionary(&document)
            .unwrap()
            .get(b"Producer")
            .unwrap()
            .clone();
        assert_eq!(
            (info, producer),
            (
                Info {
                    title: Some("The Decline of the West: An Abridged Edition".into()),
                    authors: vec!["Oswald Spengler".into(), "Ünïcode Name".into()],
                    keywords: vec!["Mythology, Norse".into(), "Civilization--History".into()],
                },
                Object::String(b"a producer".to_vec(), StringFormat::Literal),
            )
        );
        assert_eq!(Pdf.text(&path, Pdf.isbn_sections()).unwrap().len(), 1);
    }

    #[test]
    fn write_creates_info_and_xmp_when_the_file_has_neither() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bare.pdf");
        write_pdf(&path, &["x"], None, None);
        let written = Metadata {
            title: Some("Only a title".into()),
            ..Metadata::default()
        };
        Pdf.write(&path, &written).unwrap();
        let document = load(&path).unwrap();
        assert_eq!(
            (
                Pdf.read(&path).unwrap(),
                Info::read(&document).title,
                xmp_packet(&document).is_some(),
            ),
            (written, Some("Only a title".into()), true)
        );
    }

    #[test]
    fn xmp_wins_over_info_when_they_disagree() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("disagree.pdf");
        let xmp = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title><rdf:Alt><rdf:li xml:lang="x-default">XMP Title</rdf:li></rdf:Alt></dc:title>
  </rdf:Description></rdf:RDF></x:xmpmeta>"#;
        let info = dictionary! {
            "Title" => Object::string_literal("Info Title: Info Subtitle"),
            "Author" => Object::string_literal("First Author & Second Author; Third"),
            "Keywords" => Object::string_literal("History; Philosophy ;"),
        };
        write_pdf(&path, &["x"], Some(info), Some(xmp));
        assert_eq!(
            Pdf.read(&path).unwrap(),
            Metadata {
                title: Some("XMP Title".into()),
                creators: vec![
                    author("First Author".into()),
                    author("Second Author".into()),
                    author("Third".into()),
                ],
                subjects: vec!["History".into(), "Philosophy".into()],
                ..Metadata::default()
            }
        );
    }

    #[test]
    fn info_fills_a_file_without_xmp() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("info.pdf");
        let info = dictionary! {
            "Title" => text_string("Édition: Sous-titre"),
            "Author" => text_string("  "),
        };
        write_pdf(&path, &["x"], Some(info), None);
        assert_eq!(
            Pdf.read(&path).unwrap(),
            Metadata {
                title: Some("Édition".into()),
                subtitle: Some("Sous-titre".into()),
                ..Metadata::default()
            }
        );
    }

    #[test]
    fn text_returns_the_selected_pages_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pages.pdf");
        let pages: Vec<String> = (1..=20).map(|page| format!("page {page}")).collect();
        let pages: Vec<&str> = pages.iter().map(String::as_str).collect();
        write_pdf(&path, &pages, None, None);
        let text = Pdf.text(&path, Sections { first: 2, last: 1 }).unwrap();
        let trimmed: Vec<&str> = text.iter().map(|page| page.trim()).collect();
        assert_eq!(trimmed, ["page 1", "page 2", "page 20"]);
    }

    #[test]
    fn malformed_files_are_errors() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("broken.pdf");
        std::fs::write(&path, "%PDF-1.7\nnot a pdf").unwrap();
        assert!(matches!(Pdf.read(&path), Err(FormatError::Pdf(_))));
        assert!(Pdf.text(&path, Pdf.isbn_sections()).is_err());
        assert!(Pdf.write(&path, &Metadata::default()).is_err());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "%PDF-1.7\nnot a pdf"
        );
        assert!(matches!(
            Pdf.read(&dir.path().join("missing.pdf")),
            Err(FormatError::Io { .. })
        ));
    }

    #[test]
    fn a_malformed_xmp_packet_is_read_as_empty_and_info_supplies_the_values() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bad-xmp.pdf");
        let info = dictionary! {
            "Title" => Object::string_literal("Info Title"),
            "Author" => Object::string_literal("Oswald Spengler"),
        };
        write_pdf(&path, &["x"], Some(info), Some("<x:xmpmeta><dc:title>"));
        assert_eq!(
            Pdf.read(&path).unwrap(),
            Metadata {
                title: Some("Info Title".into()),
                creators: vec![author("Oswald Spengler".into())],
                ..Metadata::default()
            }
        );
        Pdf.write(&path, &metadata()).unwrap();
        assert_eq!(Pdf.read(&path).unwrap(), metadata());
    }

    #[test]
    fn a_rewrite_keeps_the_xmp_properties_that_folio_does_not_own() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("kept.pdf");
        let xmp = r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:xmp="http://ns.adobe.com/xap/1.0/">
  <rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:prism="http://prismstandard.org/namespaces/basic/2.0/" xmp:CreatorTool="Scanner &amp; OCR" prism:isbn="9780140447552">
    <dc:title><rdf:Alt><rdf:li xml:lang="x-default">Old Title</rdf:li></rdf:Alt></dc:title>
    <dc:rights><rdf:Alt><rdf:li xml:lang="x-default">Public domain</rdf:li></rdf:Alt></dc:rights>
  </rdf:Description>
  <rdf:Description rdf:about="" xmlns:pdfaid="http://www.aiim.org/pdfa/ns/id/" pdfaid:part="2"/>
</rdf:RDF></x:xmpmeta>
<?xpacket end="w"?>"#;
        write_pdf(&path, &["x"], None, Some(xmp));
        Pdf.write(&path, &metadata()).unwrap();
        let packet = xmp_packet(&load(&path).unwrap()).unwrap();
        let root = crate::core::xml::parse(&packet).unwrap();
        let property = |namespace: &str, name: &str| {
            root.descendants()
                .into_iter()
                .filter(|element| element.is(namespace, name))
                .filter_map(crate::core::xml::Element::trimmed_text)
                .collect::<Vec<_>>()
        };
        let attribute = |namespace: &str, name: &str| {
            root.descendants()
                .into_iter()
                .filter_map(|element| element.attribute(Some(namespace), name))
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            (
                Pdf.read(&path).unwrap(),
                property("http://purl.org/dc/elements/1.1/", "rights"),
                attribute("http://ns.adobe.com/xap/1.0/", "CreatorTool"),
                attribute("http://www.aiim.org/pdfa/ns/id/", "part"),
                property("http://purl.org/dc/elements/1.1/", "title"),
            ),
            (
                metadata(),
                vec!["Public domain".to_owned()],
                vec!["Scanner & OCR".to_owned()],
                vec!["2".to_owned()],
                vec!["The Decline of the West: An Abridged Edition".to_owned()],
            )
        );
    }

    #[test]
    fn a_signed_pdf_is_blocked_and_not_rewritten() {
        let dir = tempfile::tempdir().unwrap();
        let signed = dir.path().join("signed.pdf");
        let plain = dir.path().join("plain.pdf");
        write_pdf(&signed, &["x"], None, None);
        write_pdf(&plain, &["x"], None, None);
        super::testing::sign(&signed);
        let before = std::fs::read(&signed).unwrap();
        assert_eq!(
            (
                Pdf.write_block(&signed).unwrap(),
                Pdf.write_block(&plain).unwrap()
            ),
            (Some(WriteBlock::Signed), None)
        );
        assert!(matches!(
            Pdf.write(&signed, &metadata()),
            Err(FormatError::Signed)
        ));
        assert_eq!(std::fs::read(&signed).unwrap(), before);
    }

    #[test]
    fn an_encrypted_pdf_is_read_and_not_rewritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("encrypted.pdf");
        let info = dictionary! { "Title" => Object::string_literal("Locked") };
        write_pdf(&path, &["x"], Some(info), None);
        let mut document = Document::load(&path).unwrap();
        let id = Object::string_literal("0123456789abcdef");
        document.trailer.set("ID", vec![id.clone(), id]);
        let version = lopdf::EncryptionVersion::V2 {
            document: &document,
            owner_password: "owner",
            user_password: "",
            key_length: 128,
            permissions: lopdf::Permissions::all(),
        };
        let state = lopdf::EncryptionState::try_from(version).unwrap();
        document.encrypt(&state).unwrap();
        document.save(&path).unwrap();
        let before = std::fs::read(&path).unwrap();
        assert_eq!(
            (
                Pdf.read(&path).unwrap().title.as_deref(),
                Pdf.write_block(&path).unwrap()
            ),
            (Some("Locked"), Some(WriteBlock::Encrypted))
        );
        assert!(matches!(
            Pdf.write(&path, &Metadata::default()),
            Err(FormatError::Encrypted)
        ));
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    #[test]
    fn titles_split_at_the_first_separator() {
        let cases = [
            (None, (None, None)),
            (Some("Plain"), (Some("Plain"), None)),
            (Some("A: B: C"), (Some("A"), Some("B: C"))),
            (Some("A:B"), (Some("A:B"), None)),
        ];
        for (title, (main, subtitle)) in cases {
            let (actual_main, actual_subtitle) = split_title(title.map(String::from));
            assert_eq!(
                (actual_main.as_deref(), actual_subtitle.as_deref()),
                (main, subtitle),
                "{title:?}"
            );
        }
    }
}
