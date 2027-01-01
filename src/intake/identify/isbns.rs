//! The ISBN candidates of a file, from the first of these places that has any: the embedded
//! identifiers, the file name, and the text of the format's front and back sections (the first
//! 10 and last 5 pages of a PDF, the first and last spine documents of an EPUB).

use std::path::Path;

use crate::core::isbn;
use crate::core::model::edition::IdentifierScheme;
use crate::formats::{Format, FormatError, Metadata};

/// The valid ISBNs of the file as 13 digits, in order of first appearance. The text is read only
/// when neither the metadata nor the file name has an ISBN.
///
/// # Errors
///
/// Returns [`FormatError`] when the text must be read and cannot be.
pub fn isbn_candidates(
    format: &dyn Format,
    path: &Path,
    embedded: &Metadata,
) -> Result<Vec<String>, FormatError> {
    let from_metadata = unique(
        embedded
            .identifiers
            .iter()
            .filter(|identifier| {
                matches!(
                    identifier.scheme,
                    IdentifierScheme::Isbn13 | IdentifierScheme::Isbn10
                )
            })
            .filter_map(|identifier| isbn::normalize(&identifier.value).ok()),
    );
    if !from_metadata.is_empty() {
        return Ok(from_metadata);
    }
    let name = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let from_name = isbn::extract(&name);
    if !from_name.is_empty() {
        return Ok(from_name);
    }
    let sections = format.text(path, format.isbn_sections())?;
    Ok(unique(sections.iter().flat_map(|text| isbn::extract(text))))
}

fn unique(isbns: impl Iterator<Item = String>) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for isbn in isbns {
        if !found.contains(&isbn) {
            found.push(isbn);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::edition::Identifier;
    use crate::formats::epub::Epub;
    use crate::formats::epub::testing::{CONTAINER, package, write_epub};
    use crate::formats::pdf::Pdf;
    use crate::formats::pdf::testing::write_pdf;

    const ISBN: &str = "9780195066340";
    const OTHER: &str = "9780140447552";

    fn metadata(isbns: &[&str]) -> Metadata {
        Metadata {
            identifiers: isbns
                .iter()
                .map(|value| Identifier {
                    scheme: IdentifierScheme::Isbn13,
                    value: (*value).into(),
                })
                .collect(),
            ..Metadata::default()
        }
    }

    /// A PDF of `count` pages whose page `isbn_page` (1-based) prints the ISBN.
    fn pdf(dir: &Path, name: &str, count: usize, isbn_page: Option<usize>) -> std::path::PathBuf {
        let path = dir.join(name);
        let pages: Vec<String> = (1..=count)
            .map(|page| {
                if Some(page) == isbn_page {
                    "ISBN 0-19-506634-0".to_owned()
                } else {
                    format!("page {page}")
                }
            })
            .collect();
        let pages: Vec<&str> = pages.iter().map(String::as_str).collect();
        write_pdf(&path, &pages, None, None);
        path
    }

    #[test]
    fn the_first_place_with_an_isbn_supplies_the_candidates() {
        let dir = tempfile::tempdir().unwrap();
        let named = pdf(
            dir.path(),
            &format!("Spengler - Decline [{OTHER}].pdf"),
            1,
            Some(1),
        );
        let plain = pdf(dir.path(), "plain.pdf", 30, Some(2));
        let cases: [(&Path, Metadata, &[&str]); 4] = [
            (&named, metadata(&[ISBN, ISBN, OTHER]), &[ISBN, OTHER]),
            (&named, metadata(&[]), &[OTHER]),
            (&plain, metadata(&[]), &[ISBN]),
            (&plain, metadata(&[OTHER]), &[OTHER]),
        ];
        for (path, embedded, expected) in cases {
            assert_eq!(
                isbn_candidates(&Pdf, path, &embedded).unwrap(),
                expected,
                "{}",
                path.display()
            );
        }
    }

    #[test]
    fn pdf_text_is_read_from_the_first_ten_and_last_five_pages_only() {
        let dir = tempfile::tempdir().unwrap();
        let cases = [(10, true), (11, false), (25, false), (26, true), (30, true)];
        for (page, found) in cases {
            let path = pdf(dir.path(), &format!("p{page}.pdf"), 30, Some(page));
            let expected: &[&str] = if found { &[ISBN] } else { &[] };
            assert_eq!(
                isbn_candidates(&Pdf, &path, &Metadata::default()).unwrap(),
                expected,
                "page {page}"
            );
        }
    }

    #[test]
    fn epub_text_is_read_from_the_first_and_last_spine_documents() {
        let dir = tempfile::tempdir().unwrap();
        let chapter = |body: &str| {
            format!(
                "<html xmlns=\"http://www.w3.org/1999/xhtml\"><body><p>{body}</p></body></html>"
            )
        };
        let opf = package("<dc:title>T</dc:title>", &["a.xhtml", "b.xhtml", "c.xhtml"]);
        let cases = [("a.xhtml", true), ("b.xhtml", false), ("c.xhtml", true)];
        for (with_isbn, found) in cases {
            let path = dir.path().join(format!("{with_isbn}.epub"));
            let body = |name: &str| {
                chapter(if name == with_isbn {
                    "ISBN 978-0-19-506634-0"
                } else {
                    "text"
                })
            };
            let (a, b, c) = (body("a.xhtml"), body("b.xhtml"), body("c.xhtml"));
            write_epub(
                &path,
                &[
                    ("META-INF/container.xml", CONTAINER),
                    ("OEBPS/content.opf", &opf),
                    ("OEBPS/a.xhtml", &a),
                    ("OEBPS/b.xhtml", &b),
                    ("OEBPS/c.xhtml", &c),
                ],
            );
            let expected: &[&str] = if found { &[ISBN] } else { &[] };
            assert_eq!(
                isbn_candidates(&Epub, &path, &Metadata::default()).unwrap(),
                expected,
                "{with_isbn}"
            );
        }
    }

    #[test]
    fn unreadable_text_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("broken.pdf");
        std::fs::write(&path, "%PDF-1.7 broken").unwrap();
        assert!(isbn_candidates(&Pdf, &path, &Metadata::default()).is_err());
    }
}
