//! The EPUB package document: reading its metadata and spine, and replacing its metadata with
//! EPUB 3 elements and refinements plus calibre's series meta.

use std::collections::HashSet;
use std::fmt::Write as _;

use crate::core::model::edition::Series;
use crate::core::model::role::Role;
use crate::core::xml::{self, Element, escape};
use crate::formats::{
    Creator, FormatError, Metadata, format_identifier, non_empty, parse_identifier,
};

const OPF: &str = "http://www.idpf.org/2007/opf";
const DC: &str = "http://purl.org/dc/elements/1.1/";
const PART: &str = "the package document";
const MARC_RELATORS: &str = "marc:relators";
const CALIBRE_SERIES: &str = "calibre:series";
const CALIBRE_SERIES_INDEX: &str = "calibre:series_index";
const INDENT: &str = "\n    ";

/// The Dublin Core elements that a write replaces.
const OWNED_DC: [&str; 8] = [
    "title",
    "creator",
    "contributor",
    "language",
    "publisher",
    "date",
    "subject",
    "identifier",
];

/// The `meta` properties that a write replaces.
const OWNED_PROPERTIES: [&str; 2] = ["belongs-to-collection", "dcterms:modified"];

/// A `meta` element that refines another element: `<meta refines="#id" property="…">`.
struct Refinement<'a> {
    target: &'a str,
    property: &'a str,
    scheme: Option<&'a str>,
    value: String,
}

pub(super) fn read(opf: &str) -> Result<Metadata, FormatError> {
    let package = xml::parse(opf).map_err(FormatError::xml(PART))?;
    let metadata = metadata_element(&package)?;
    let refinements = refinements(metadata);
    let refined = |element: &Element, property: &str| refinement(&refinements, element, property);
    let dc = |name| metadata.elements_named(DC, name);
    let titles: Vec<(&Element, Option<String>)> = dc("title")
        .map(|title| (title, refined(title, "title-type").map(|r| r.value.clone())))
        .collect();
    let title = titles
        .iter()
        .find(|(_, kind)| kind.as_deref() == Some("main"))
        .or_else(|| {
            titles
                .iter()
                .find(|(_, kind)| kind.as_deref() != Some("subtitle"))
        });
    let subtitle = titles
        .iter()
        .find(|(_, kind)| kind.as_deref() == Some("subtitle"));
    Ok(Metadata {
        title: title.and_then(|(element, _)| element.trimmed_text()),
        subtitle: subtitle.and_then(|(element, _)| element.trimmed_text()),
        creators: metadata
            .elements()
            .filter(|element| element.is(DC, "creator") || element.is(DC, "contributor"))
            .filter_map(|element| creator(element, &refinements))
            .collect(),
        language: dc("language").find_map(Element::trimmed_text),
        publisher: dc("publisher").find_map(Element::trimmed_text),
        date: dc("date").find_map(Element::trimmed_text),
        identifiers: dc("identifier")
            .filter_map(|element| {
                let scheme = element.attribute(Some(OPF), "scheme");
                parse_identifier(&element.text(), scheme)
            })
            .fold(Vec::new(), |mut identifiers, identifier| {
                if !identifiers.contains(&identifier) {
                    identifiers.push(identifier);
                }
                identifiers
            }),
        series: series(metadata, &refinements),
        subjects: dc("subject").filter_map(Element::trimmed_text).collect(),
        genre: None,
    })
}

/// The `href` of each spine item in reading order.
pub(super) fn spine(opf: &str) -> Result<Vec<String>, FormatError> {
    let package = xml::parse(opf).map_err(FormatError::xml(PART))?;
    let manifest = package.element(OPF, "manifest");
    let Some(spine) = package.element(OPF, "spine") else {
        return Ok(Vec::new());
    };
    Ok(spine
        .elements_named(OPF, "itemref")
        .filter_map(|itemref| itemref.attribute(None, "idref"))
        .filter_map(|idref| {
            manifest?
                .elements_named(OPF, "item")
                .find(|item| item.attribute(None, "id") == Some(idref))?
                .attribute(None, "href")
                .map(str::to_owned)
        })
        .collect())
}

/// Returns the package document with its metadata replaced: every element that `metadata`
/// describes, with its refinements, is removed and written anew; the package's unique
/// identifier and every other element are kept as they were.
pub(super) fn write(opf: &str, metadata: &Metadata, modified: &str) -> Result<String, FormatError> {
    let package = xml::parse(opf).map_err(FormatError::xml(PART))?;
    let element = metadata_element(&package)?;
    let unique_id = package.attribute(None, "unique-identifier");
    let owned = owned_ids(element, unique_id);
    let kept: Vec<&Element> = element
        .elements()
        .filter(|child| !is_owned(child, unique_id, &owned))
        .collect();
    let unique = kept
        .iter()
        .find(|child| child.is(DC, "identifier"))
        .and_then(|identifier| parse_identifier(&identifier.text(), None));
    let meta = qualified(&element.qname, "meta");
    let mut content = String::new();
    for child in &kept {
        content.push_str(INDENT);
        content.push_str(&opf[child.span.clone()]);
    }
    content.push_str(&generated(metadata, unique.as_ref(), &meta, modified));
    let start_tag = start_tag(opf, element);
    Ok(format!(
        "{}{start_tag}{content}\n  </{}>{}",
        &opf[..element.span.start],
        element.qname,
        &opf[element.span.end..]
    ))
}

fn metadata_element(package: &Element) -> Result<&Element, FormatError> {
    package
        .element(OPF, "metadata")
        .ok_or(FormatError::Malformed {
            reason: "the package document has no metadata element",
        })
}

fn refinements(metadata: &Element) -> Vec<Refinement<'_>> {
    metadata
        .elements_named(OPF, "meta")
        .filter_map(|meta| {
            Some(Refinement {
                target: meta.attribute(None, "refines")?.strip_prefix('#')?,
                property: meta.attribute(None, "property")?,
                scheme: meta.attribute(None, "scheme"),
                value: meta.trimmed_text()?,
            })
        })
        .collect()
}

fn refinement<'a>(
    refinements: &'a [Refinement],
    element: &Element,
    property: &str,
) -> Option<&'a Refinement<'a>> {
    let id = element.attribute(None, "id")?;
    refinements
        .iter()
        .find(|refinement| refinement.target == id && refinement.property == property)
}

/// Reads a creator's role from an EPUB 3 `role` refinement or the EPUB 2 `opf:role` attribute,
/// and its sort form from a `file-as` refinement or the `opf:file-as` attribute.
fn creator(element: &Element, refinements: &[Refinement]) -> Option<Creator> {
    let role = refinement(refinements, element, "role")
        .filter(|role| role.scheme.is_none_or(|scheme| scheme == MARC_RELATORS))
        .map(|role| role.value.clone())
        .or_else(|| element.attribute(Some(OPF), "role").map(str::to_owned));
    let file_as = refinement(refinements, element, "file-as")
        .map(|file_as| file_as.value.clone())
        .or_else(|| element.attribute(Some(OPF), "file-as").and_then(non_empty));
    Some(Creator {
        name: element.trimmed_text()?,
        role: role.as_deref().and_then(Role::from_code),
        file_as,
    })
}

/// Reads the series from an EPUB 3 `belongs-to-collection` of type `series`, then from
/// calibre's `calibre:series` and `calibre:series_index` meta.
fn series(metadata: &Element, refinements: &[Refinement]) -> Option<Series> {
    let metas: Vec<&Element> = metadata.elements_named(OPF, "meta").collect();
    let collection = metas.iter().find(|meta| {
        meta.attribute(None, "property") == Some("belongs-to-collection")
            && refinement(refinements, meta, "collection-type")
                .is_some_and(|kind| kind.value == "series")
    });
    if let Some(collection) = collection
        && let Some(title) = collection.trimmed_text()
    {
        return Some(Series {
            title,
            number: refinement(refinements, collection, "group-position")
                .map(|position| position.value.clone()),
        });
    }
    let named = |name: &str| {
        metas
            .iter()
            .find(|meta| meta.attribute(None, "name") == Some(name))
            .and_then(|meta| meta.attribute(None, "content"))
            .and_then(non_empty)
    };
    Some(Series {
        title: named(CALIBRE_SERIES)?,
        number: named(CALIBRE_SERIES_INDEX),
    })
}

/// The ids of the elements that a write replaces, including `meta` elements that refine them.
fn owned_ids<'a>(metadata: &'a Element, unique_id: Option<&str>) -> HashSet<&'a str> {
    let mut owned: HashSet<&str> = metadata
        .elements()
        .filter(|child| is_owned_directly(child, unique_id))
        .filter_map(|child| child.attribute(None, "id"))
        .collect();
    loop {
        let before = owned.len();
        for child in metadata.elements() {
            if let (Some(id), Some(target)) = (child.attribute(None, "id"), refines(child))
                && owned.contains(target)
            {
                owned.insert(id);
            }
        }
        if owned.len() == before {
            return owned;
        }
    }
}

fn is_owned(child: &Element, unique_id: Option<&str>, owned: &HashSet<&str>) -> bool {
    is_owned_directly(child, unique_id)
        || refines(child).is_some_and(|target| owned.contains(target))
}

fn is_owned_directly(child: &Element, unique_id: Option<&str>) -> bool {
    if child.namespace.as_deref() == Some(DC) {
        let unique = child.name == "identifier"
            && unique_id.is_some_and(|id| child.attribute(None, "id") == Some(id));
        return OWNED_DC.contains(&child.name.as_str()) && !unique;
    }
    child.is(OPF, "meta")
        && (child.attribute(None, "property").is_some_and(|property| {
            OWNED_PROPERTIES.contains(&property) && refines(child).is_none()
        }) || child
            .attribute(None, "name")
            .is_some_and(|name| name == CALIBRE_SERIES || name == CALIBRE_SERIES_INDEX))
}

fn refines(element: &Element) -> Option<&str> {
    element.attribute(None, "refines")?.strip_prefix('#')
}

/// The metadata elements that `metadata` describes, each on its own line.
fn generated(
    metadata: &Metadata,
    unique: Option<&crate::core::model::edition::Identifier>,
    meta: &str,
    modified: &str,
) -> String {
    let mut out = String::new();
    let mut line = |text: String| {
        out.push_str(INDENT);
        out.push_str(&text);
    };
    let refine = |id: &str, property: &str, value: &str| {
        format!(
            r##"<{meta} refines="#{id}" property="{property}">{}</{meta}>"##,
            escape(value)
        )
    };
    for identifier in metadata
        .identifiers
        .iter()
        .filter(|identifier| Some(*identifier) != unique)
    {
        line(format!(
            "<dc:identifier>{}</dc:identifier>",
            escape(&format_identifier(identifier))
        ));
    }
    let titles = [("main", &metadata.title), ("subtitle", &metadata.subtitle)];
    for (kind, title) in titles {
        if let Some(title) = title {
            let id = format!("folio-{kind}");
            line(format!(
                r#"<dc:title id="{id}">{}</dc:title>"#,
                escape(title)
            ));
            line(refine(&id, "title-type", kind));
        }
    }
    for (index, creator) in metadata.creators.iter().enumerate() {
        let element = match creator.role {
            None | Some(Role::Author) => "creator",
            Some(_) => "contributor",
        };
        let id = format!("folio-{element}-{}", index + 1);
        line(format!(
            r#"<dc:{element} id="{id}">{}</dc:{element}>"#,
            escape(&creator.name)
        ));
        if let Some(role) = creator.role {
            line(format!(
                r##"<{meta} refines="#{id}" property="role" scheme="{MARC_RELATORS}">{}</{meta}>"##,
                role.code()
            ));
        }
        if let Some(file_as) = &creator.file_as {
            line(refine(&id, "file-as", file_as));
        }
    }
    let simple = [
        ("language", &metadata.language),
        ("publisher", &metadata.publisher),
        ("date", &metadata.date),
    ];
    for (name, value) in simple {
        if let Some(value) = value {
            line(format!("<dc:{name}>{}</dc:{name}>", escape(value)));
        }
    }
    for subject in &metadata.subjects {
        line(format!("<dc:subject>{}</dc:subject>", escape(subject)));
    }
    if let Some(series) = &metadata.series {
        line(format!(
            r#"<{meta} property="belongs-to-collection" id="folio-series">{}</{meta}>"#,
            escape(&series.title)
        ));
        line(refine("folio-series", "collection-type", "series"));
        if let Some(number) = &series.number {
            line(refine("folio-series", "group-position", number));
        }
        line(format!(
            r#"<{meta} name="{CALIBRE_SERIES}" content="{}"/>"#,
            escape(&series.title)
        ));
        if let Some(number) = &series.number {
            line(format!(
                r#"<{meta} name="{CALIBRE_SERIES_INDEX}" content="{}"/>"#,
                escape(number)
            ));
        }
    }
    line(format!(
        r#"<{meta} property="dcterms:modified">{}</{meta}>"#,
        escape(modified)
    ));
    out
}

/// The start tag of the metadata element as written, with `xmlns:dc` declared on it, and
/// opened when the element was empty.
fn start_tag(opf: &str, element: &Element) -> String {
    let source = &opf[element.start_tag.clone()];
    let body = source
        .trim_end_matches('>')
        .trim_end()
        .trim_end_matches('/')
        .trim_end();
    let mut tag = body.to_owned();
    if !source.contains("xmlns:dc=") {
        let _ = write!(tag, r#" xmlns:dc="{DC}""#);
    }
    tag.push('>');
    tag
}

/// The name `local` with the prefix of `qname`, such as `opf:meta` for `opf:metadata`.
fn qualified(qname: &str, local: &str) -> String {
    match qname.split_once(':') {
        Some((prefix, _)) => format!("{prefix}:{local}"),
        None => local.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::package;
    use super::*;
    use crate::core::model::edition::{Identifier, IdentifierScheme};

    fn creator(name: &str, role: Option<Role>, file_as: Option<&str>) -> Creator {
        Creator {
            name: name.into(),
            role,
            file_as: file_as.map(Into::into),
        }
    }

    #[test]
    fn read_parses_epub3_refinements() {
        let opf = package(
            r##"<dc:identifier id="uid">urn:isbn:9780195066340</dc:identifier>
    <dc:identifier>urn:uuid:5d1f7c1e-0f5e-4a55-9d0a-5b7f0c3c2e11</dc:identifier>
    <dc:identifier>0-19-506634-0</dc:identifier>
    <dc:title id="t2">An Abridged Edition</dc:title>
    <meta refines="#t2" property="title-type">subtitle</meta>
    <dc:title id="t1">The Decline
      of the West</dc:title>
    <meta refines="#t1" property="title-type">main</meta>
    <dc:creator id="c1">Oswald Spengler</dc:creator>
    <meta refines="#c1" property="role" scheme="marc:relators">aut</meta>
    <meta refines="#c1" property="file-as">Spengler, Oswald</meta>
    <dc:contributor id="c2">Charles Francis Atkinson</dc:contributor>
    <meta refines="#c2" property="role" scheme="marc:relators">trl</meta>
    <dc:contributor id="c3">Someone</dc:contributor>
    <meta refines="#c3" property="role" scheme="onix:codelist17">B06</meta>
    <dc:language>en</dc:language>
    <dc:publisher>Oxford University Press</dc:publisher>
    <dc:date>1991</dc:date>
    <dc:subject>Civilization</dc:subject>
    <meta property="belongs-to-collection" id="s1">Oxford Paperbacks</meta>
    <meta refines="#s1" property="collection-type">series</meta>
    <meta refines="#s1" property="group-position">2</meta>
    <meta name="calibre:series" content="Other"/>"##,
            &[],
        );
        assert_eq!(
            read(&opf).unwrap(),
            Metadata {
                title: Some("The Decline of the West".into()),
                subtitle: Some("An Abridged Edition".into()),
                creators: vec![
                    creator(
                        "Oswald Spengler",
                        Some(Role::Author),
                        Some("Spengler, Oswald")
                    ),
                    creator("Charles Francis Atkinson", Some(Role::Translator), None),
                    creator("Someone", None, None),
                ],
                language: Some("en".into()),
                publisher: Some("Oxford University Press".into()),
                date: Some("1991".into()),
                identifiers: vec![Identifier {
                    scheme: IdentifierScheme::Isbn13,
                    value: "9780195066340".into(),
                }],
                series: Some(Series {
                    title: "Oxford Paperbacks".into(),
                    number: Some("2".into()),
                }),
                subjects: vec!["Civilization".into()],
                genre: None,
            }
        );
    }

    #[test]
    fn read_parses_epub2_attributes_and_calibre_series() {
        let opf = r#"<?xml version="1.0"?>
<package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:opf="http://www.idpf.org/2007/opf">
    <dc:title>Prose Edda</dc:title>
    <dc:creator opf:role="aut" opf:file-as="Snorri Sturluson">Snorri Sturluson</dc:creator>
    <dc:contributor opf:role="trl">Jesse L. Byock</dc:contributor>
    <dc:identifier id="uid" opf:scheme="ISBN">0140447555</dc:identifier>
    <meta name="calibre:series" content="Penguin Classics"/>
    <meta name="calibre:series_index" content="4.0"/>
  </metadata>
</package>"#;
        let metadata = read(opf).unwrap();
        assert_eq!(
            (
                metadata.title.as_deref(),
                metadata.creators,
                metadata.identifiers,
                metadata.series,
            ),
            (
                Some("Prose Edda"),
                vec![
                    creator(
                        "Snorri Sturluson",
                        Some(Role::Author),
                        Some("Snorri Sturluson")
                    ),
                    creator("Jesse L. Byock", Some(Role::Translator), None),
                ],
                vec![Identifier {
                    scheme: IdentifierScheme::Isbn13,
                    value: "9780140447552".into(),
                }],
                Some(Series {
                    title: "Penguin Classics".into(),
                    number: Some("4.0".into()),
                }),
            )
        );
    }

    #[test]
    fn read_of_sparse_metadata_leaves_fields_empty() {
        let cases = [
            ("", Metadata::default()),
            (
                "<dc:title>  </dc:title><dc:creator> </dc:creator><meta property=\"belongs-to-collection\">X</meta>",
                Metadata::default(),
            ),
            (
                "<dc:title id=\"s\">Only a subtitle</dc:title><meta refines=\"#s\" property=\"title-type\">subtitle</meta>",
                Metadata {
                    subtitle: Some("Only a subtitle".into()),
                    ..Metadata::default()
                },
            ),
        ];
        for (content, expected) in cases {
            assert_eq!(read(&package(content, &[])).unwrap(), expected, "{content}");
        }
    }

    #[test]
    fn malformed_package_documents_are_errors() {
        for opf in [
            "<package",
            "<package xmlns=\"http://www.idpf.org/2007/opf\"/>",
            "<other/>",
        ] {
            assert!(read(opf).is_err(), "{opf}");
            assert!(
                write(opf, &Metadata::default(), "2027-01-01T00:00:00Z").is_err(),
                "{opf}"
            );
        }
    }

    #[test]
    fn write_keeps_a_prefixed_or_empty_metadata_element_well_formed() {
        let prefixed = r#"<opf:package xmlns:opf="http://www.idpf.org/2007/opf" unique-identifier="id"><opf:metadata><dc:identifier xmlns:dc="http://purl.org/dc/elements/1.1/" id="id">x</dc:identifier></opf:metadata></opf:package>"#;
        let empty =
            r#"<package xmlns="http://www.idpf.org/2007/opf"><metadata/><spine/></package>"#;
        let metadata = Metadata {
            title: Some("T & U".into()),
            series: Some(Series {
                title: "S".into(),
                number: None,
            }),
            ..Metadata::default()
        };
        for opf in [prefixed, empty] {
            let written = write(opf, &metadata, "2027-01-01T00:00:00Z").unwrap();
            let read_back = read(&written).unwrap();
            assert_eq!(
                (read_back.title.as_deref(), read_back.series),
                (Some("T & U"), metadata.series.clone()),
                "{written}"
            );
        }
    }

    #[test]
    fn write_does_not_repeat_the_unique_identifier() {
        let opf = package(
            r#"<dc:identifier id="uid">urn:isbn:9780195066340</dc:identifier>"#,
            &[],
        );
        let metadata = Metadata {
            identifiers: vec![Identifier {
                scheme: IdentifierScheme::Isbn13,
                value: "9780195066340".into(),
            }],
            ..Metadata::default()
        };
        let written = write(&opf, &metadata, "2027-01-01T00:00:00Z").unwrap();
        assert_eq!(written.matches("9780195066340").count(), 1);
    }
}
