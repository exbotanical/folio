//! The XMP packet of a PDF: Dublin Core, `xmp:Identifier`, `prism:isbn`, and calibre's series,
//! in the namespaces that calibre reads and writes.

use std::fmt::Write as _;
use std::ops::Range;

use crate::core::model::edition::{Identifier, IdentifierScheme, Series};
use crate::core::model::role::Role;
use crate::core::xml::{self, Element, escape};
use crate::formats::{Creator, FormatError, Metadata, format_identifier, parse_identifier};

const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const DC: &str = "http://purl.org/dc/elements/1.1/";
const PDF: &str = "http://ns.adobe.com/pdf/1.3/";
const XMP: &str = "http://ns.adobe.com/xap/1.0/";
const XMPIDQ: &str = "http://ns.adobe.com/xmp/Identifier/qual/1.0/";
const PRISM: &str = "http://prismstandard.org/namespaces/basic/2.0/";
const PDFX: &str = "http://ns.adobe.com/pdfx/1.3/";
const CALIBRE: &str = "http://calibre-ebook.com/xmp-namespace";
const CALIBRE_SI: &str = "http://calibre-ebook.com/xmp-namespace-series-index";
const PART: &str = "the XMP packet";

/// The properties that folio reads or writes.
const OWNED: [(&str, &str); 12] = [
    (DC, "title"),
    (DC, "creator"),
    (DC, "subject"),
    (DC, "language"),
    (DC, "publisher"),
    (DC, "date"),
    (DC, "identifier"),
    (PDF, "Keywords"),
    (XMP, "Identifier"),
    (PRISM, "isbn"),
    (PDFX, "isbn"),
    (CALIBRE, "series"),
];

/// The `rdf:Description` elements of a packet, which carry its properties.
struct Descriptions<'a>(Vec<&'a Element>);

impl<'a> Descriptions<'a> {
    /// The values of a property: each item of an `rdf:Alt`, `rdf:Seq`, or `rdf:Bag`, the text
    /// of a simple property element, and the value of a property written as an attribute.
    fn values(&self, namespace: &str, name: &str) -> Vec<String> {
        let mut values: Vec<String> = self
            .0
            .iter()
            .filter_map(|description| description.attribute(Some(namespace), name))
            .filter_map(crate::formats::non_empty)
            .collect();
        for property in self.properties(namespace, name) {
            match container(property) {
                Some(container) => values.extend(
                    container
                        .elements_named(RDF, "li")
                        .filter_map(|item| value_of(item).trimmed_text()),
                ),
                None => values.extend(value_of(property).trimmed_text()),
            }
        }
        values
    }

    /// The property elements with this name, in document order.
    fn properties(&self, namespace: &str, name: &str) -> Vec<&'a Element> {
        self.0
            .iter()
            .flat_map(|description| description.elements())
            .filter(|element| element.is(namespace, name))
            .collect()
    }

    fn first(&self, namespace: &str, name: &str) -> Option<String> {
        self.values(namespace, name).into_iter().next()
    }
}

pub(super) fn read(packet: &str) -> Result<Metadata, FormatError> {
    let root = xml::parse(packet).map_err(FormatError::xml(PART))?;
    let descriptions = Descriptions(
        root.descendants()
            .into_iter()
            .filter(|element| element.is(RDF, "Description"))
            .collect(),
    );
    Ok(Metadata {
        title: descriptions.first(DC, "title"),
        subtitle: None,
        creators: descriptions
            .values(DC, "creator")
            .into_iter()
            .map(|name| Creator {
                name,
                role: Some(Role::Author),
                file_as: None,
            })
            .collect(),
        language: descriptions.first(DC, "language"),
        publisher: descriptions.first(DC, "publisher"),
        date: descriptions.first(DC, "date"),
        identifiers: identifiers(&descriptions),
        series: series(&descriptions),
        subjects: descriptions.values(DC, "subject"),
        genre: None,
    })
}

/// The packet to store with the values of `metadata`, `title` as the joined title. When the
/// file has a well-formed packet, every property that folio does not own is kept in it, and
/// folio's properties are written in a new `rdf:Description`; otherwise the packet is new.
pub(super) fn write(existing: Option<&str>, title: Option<&str>, metadata: &Metadata) -> String {
    let description = description(title, metadata);
    existing
        .and_then(|packet| merged(packet, &description))
        .unwrap_or_else(|| packet(&description))
}

/// An `rdf:Description` with the values of `metadata` and its own namespace declarations.
fn description(title: Option<&str>, metadata: &Metadata) -> String {
    let mut properties = String::new();
    let mut property = |text: String| {
        properties.push_str("\n   ");
        properties.push_str(&text);
    };
    let container = |name: &str, kind: &str, items: &[&str]| {
        let items = items.iter().fold(String::new(), |mut text, item| {
            let _ = write!(text, "<rdf:li>{}</rdf:li>", escape(item));
            text
        });
        format!("<{name}><rdf:{kind}>{items}</rdf:{kind}></{name}>")
    };
    if let Some(title) = title {
        property(format!(
            r#"<dc:title><rdf:Alt><rdf:li xml:lang="x-default">{}</rdf:li></rdf:Alt></dc:title>"#,
            escape(title)
        ));
    }
    let authors = super::authors(metadata);
    if !authors.is_empty() {
        property(container("dc:creator", "Seq", &authors));
    }
    let subjects: Vec<&str> = metadata.subjects.iter().map(String::as_str).collect();
    if !subjects.is_empty() {
        property(container("dc:subject", "Bag", &subjects));
        property(format!(
            "<pdf:Keywords>{}</pdf:Keywords>",
            escape(&subjects.join(super::LIST_SEPARATOR))
        ));
    }
    let bags = [
        ("dc:language", "Bag", &metadata.language),
        ("dc:publisher", "Bag", &metadata.publisher),
        ("dc:date", "Seq", &metadata.date),
    ];
    for (name, kind, value) in bags {
        if let Some(value) = value {
            property(container(name, kind, &[value]));
        }
    }
    if !metadata.identifiers.is_empty() {
        property(identifier_bag(&metadata.identifiers));
    }
    for isbn in metadata
        .identifiers
        .iter()
        .filter(|identifier| is_isbn(identifier))
    {
        property(format!("<prism:isbn>{}</prism:isbn>", escape(&isbn.value)));
    }
    if let Some(series) = &metadata.series {
        let mut value = format!("<rdf:value>{}</rdf:value>", escape(&series.title));
        if let Some(number) = &series.number {
            let _ = write!(
                value,
                "<calibreSI:series_index>{}</calibreSI:series_index>",
                escape(number)
            );
        }
        property(format!(
            r#"<calibre:series rdf:parseType="Resource">{value}</calibre:series>"#
        ));
    }
    format!(
        r#"<rdf:Description rdf:about="" xmlns:rdf="{RDF}" xmlns:dc="{DC}" xmlns:pdf="{PDF}" xmlns:xmp="{XMP}" xmlns:xmpidq="{XMPIDQ}" xmlns:prism="{PRISM}" xmlns:calibre="{CALIBRE}" xmlns:calibreSI="{CALIBRE_SI}">{properties}
  </rdf:Description>"#
    )
}

/// A new packet that holds only `description`.
fn packet(description: &str) -> String {
    format!(
        r#"<?xpacket begin="{bom}" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="{RDF}">
  {description}
 </rdf:RDF>
</x:xmpmeta>
<?xpacket end="w"?>"#,
        bom = '\u{feff}'
    )
}

/// The existing packet with the properties that folio owns removed from each of its
/// descriptions and `description` appended to its `rdf:RDF`, or `None` when the packet is not
/// well-formed or has no `rdf:RDF` element with content.
fn merged(packet: &str, description: &str) -> Option<String> {
    let root = xml::parse(packet).ok()?;
    let rdf = root
        .descendants()
        .into_iter()
        .find(|element| element.is(RDF, "RDF"))?;
    let end_tag = rdf.span.start + packet[rdf.span.clone()].rfind("</")?;
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    for existing in rdf.elements_named(RDF, "Description") {
        edits.push((
            existing.start_tag.clone(),
            kept_start_tag(packet, existing)?,
        ));
        edits.extend(
            existing
                .elements()
                .filter(|property| is_owned(property.namespace.as_deref(), &property.name))
                .map(|property| (property.span.clone(), String::new())),
        );
    }
    edits.push((end_tag..end_tag, format!("{description}\n ")));
    edits.sort_by_key(|(range, _)| range.start);
    let mut merged = String::with_capacity(packet.len() + description.len());
    let mut copied = 0;
    for (range, replacement) in edits {
        merged.push_str(&packet[copied..range.start]);
        merged.push_str(&replacement);
        copied = range.end;
    }
    merged.push_str(&packet[copied..]);
    Some(merged)
}

/// The start tag of a description without the properties that folio owns written as
/// attributes.
fn kept_start_tag(packet: &str, description: &Element) -> Option<String> {
    let source = &packet[description.start_tag.clone()];
    let mut resolved = description.attributes.iter();
    let mut tag = format!("<{}", description.qname);
    for (key, value) in xml::raw_attributes(source).ok()? {
        let declaration = key == "xmlns" || key.starts_with("xmlns:");
        if !declaration {
            let attribute = resolved.next()?;
            if is_owned(attribute.namespace.as_deref(), &attribute.name) {
                continue;
            }
        }
        let quote = if value.contains('"') { '\'' } else { '"' };
        let _ = write!(tag, " {key}={quote}{value}{quote}");
    }
    tag.push_str(if source.ends_with("/>") { "/>" } else { ">" });
    Some(tag)
}

/// Whether folio reads or writes the property, so that a write replaces it.
fn is_owned(namespace: Option<&str>, name: &str) -> bool {
    OWNED.iter().any(|(owned_namespace, owned_name)| {
        namespace == Some(*owned_namespace) && name == *owned_name
    })
}

/// An `xmp:Identifier` bag whose items carry their scheme in `xmpidq:Scheme`.
fn identifier_bag(identifiers: &[Identifier]) -> String {
    let items = identifiers.iter().fold(String::new(), |mut text, identifier| {
        let written = format_identifier(identifier);
        let (scheme, value) = written
            .trim_start_matches("urn:")
            .split_once(':')
            .unwrap_or_default();
        let _ = write!(
            text,
            r#"<rdf:li rdf:parseType="Resource"><xmpidq:Scheme>{}</xmpidq:Scheme><rdf:value>{}</rdf:value></rdf:li>"#,
            escape(scheme),
            escape(value)
        );
        text
    });
    format!("<xmp:Identifier><rdf:Bag>{items}</rdf:Bag></xmp:Identifier>")
}

/// Reads identifiers as calibre does: `xmp:Identifier` with `xmpidq:Scheme`, then `prism:isbn`
/// and `pdfx:isbn`, then `dc:identifier`.
fn identifiers(descriptions: &Descriptions) -> Vec<Identifier> {
    let mut found: Vec<Identifier> = Vec::new();
    for property in descriptions.properties(XMP, "Identifier") {
        let items: Vec<&Element> = match container(property) {
            Some(container) => container.elements_named(RDF, "li").collect(),
            None => vec![property],
        };
        for item in items {
            let value = value_of(item);
            let scheme = value
                .element(XMPIDQ, "Scheme")
                .and_then(Element::trimmed_text)
                .or_else(|| value.attribute(Some(XMPIDQ), "Scheme").map(str::to_owned));
            let text = value
                .element(RDF, "value")
                .map_or_else(|| value.text(), Element::text);
            found.extend(parse_identifier(&text, scheme.as_deref()));
        }
    }
    let isbns = [(PRISM, "isbn"), (PDFX, "isbn")]
        .into_iter()
        .flat_map(|(namespace, name)| descriptions.values(namespace, name))
        .filter_map(|value| parse_identifier(&value, Some("isbn")));
    let dc = descriptions
        .values(DC, "identifier")
        .into_iter()
        .filter_map(|value| parse_identifier(&value, None));
    for identifier in isbns.chain(dc) {
        found.push(identifier);
    }
    found
        .into_iter()
        .fold(Vec::new(), |mut unique, identifier| {
            if !unique.contains(&identifier) {
                unique.push(identifier);
            }
            unique
        })
}

fn series(descriptions: &Descriptions) -> Option<Series> {
    let property = descriptions
        .properties(CALIBRE, "series")
        .into_iter()
        .next()?;
    let value = value_of(property);
    let title = value.element(RDF, "value")?.trimmed_text()?;
    Some(Series {
        title,
        number: value
            .element(CALIBRE_SI, "series_index")
            .and_then(Element::trimmed_text),
    })
}

fn is_isbn(identifier: &Identifier) -> bool {
    matches!(
        identifier.scheme,
        IdentifierScheme::Isbn13 | IdentifierScheme::Isbn10
    )
}

/// The `rdf:Alt`, `rdf:Seq`, or `rdf:Bag` of an array property.
fn container(property: &Element) -> Option<&Element> {
    property
        .elements()
        .find(|child| ["Alt", "Seq", "Bag"].iter().any(|kind| child.is(RDF, kind)))
}

/// The element that carries a structured value: a nested `rdf:Description`, or the element
/// itself when it uses `rdf:parseType="Resource"` or is a simple value.
fn value_of(element: &Element) -> &Element {
    element.element(RDF, "Description").unwrap_or(element)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn isbn() -> Identifier {
        Identifier {
            scheme: IdentifierScheme::Isbn13,
            value: "9780195066340".into(),
        }
    }

    #[test]
    fn read_accepts_each_form_of_an_identifier() {
        let wrap = |body: &str| {
            format!(
                r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="{RDF}"><rdf:Description rdf:about="" xmlns:xmp="{XMP}" xmlns:xmpidq="{XMPIDQ}" xmlns:prism="{PRISM}" xmlns:pdfx="{PDFX}" xmlns:dc="{DC}" {body}</rdf:Description></rdf:RDF></x:xmpmeta>"#
            )
        };
        let doi = Identifier {
            scheme: IdentifierScheme::Doi,
            value: "10.1000/182".into(),
        };
        let cases = [
            (
                wrap(
                    r#"><xmp:Identifier><rdf:Bag><rdf:li rdf:parseType="Resource"><xmpidq:Scheme>ISBN</xmpidq:Scheme><rdf:value>0-19-506634-0</rdf:value></rdf:li></rdf:Bag></xmp:Identifier>"#,
                ),
                vec![isbn()],
            ),
            (
                wrap(
                    "><xmp:Identifier><rdf:Bag><rdf:li><rdf:Description><xmpidq:Scheme>doi</xmpidq:Scheme><rdf:value>10.1000/182</rdf:value></rdf:Description></rdf:li></rdf:Bag></xmp:Identifier>",
                ),
                vec![doi],
            ),
            (wrap(r#"prism:isbn="9780195066340">"#), vec![isbn()]),
            (
                wrap("><pdfx:isbn>978-0-19-506634-0</pdfx:isbn>"),
                vec![isbn()],
            ),
            (
                wrap(
                    "><dc:identifier>urn:isbn:9780195066340</dc:identifier><prism:isbn>9780195066340</prism:isbn>",
                ),
                vec![isbn()],
            ),
            (
                wrap(
                    "><xmp:Identifier><rdf:Bag><rdf:li>uuid:1234</rdf:li></rdf:Bag></xmp:Identifier>",
                ),
                vec![],
            ),
        ];
        for (packet, expected) in cases {
            assert_eq!(read(&packet).unwrap().identifiers, expected, "{packet}");
        }
    }

    #[test]
    fn a_written_packet_reads_back() {
        let metadata = Metadata {
            title: Some("A <title> & more".into()),
            creators: vec![Creator {
                name: "Oswald Spengler".into(),
                role: Some(Role::Author),
                file_as: None,
            }],
            identifiers: vec![isbn()],
            series: Some(Series {
                title: "S".into(),
                number: None,
            }),
            subjects: vec!["One".into()],
            ..Metadata::default()
        };
        assert_eq!(
            read(&write(None, metadata.title.as_deref(), &metadata)).unwrap(),
            metadata
        );
        assert_eq!(
            read(&write(None, None, &Metadata::default())).unwrap(),
            Metadata::default()
        );
    }

    #[test]
    fn write_omits_contributors_without_the_author_role() {
        let metadata = Metadata {
            creators: vec![Creator {
                name: "Translator".into(),
                role: Some(Role::Translator),
                file_as: None,
            }],
            ..Metadata::default()
        };
        assert_eq!(read(&write(None, None, &metadata)).unwrap().creators, []);
    }
}
