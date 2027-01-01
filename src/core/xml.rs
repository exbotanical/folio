//! A namespace-resolved element tree of a small XML document, with the byte range of each
//! element in the source so that a writer can copy elements it does not change.

use std::ops::Range;

use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesStart, Event};
use quick_xml::name::ResolveResult;
use quick_xml::{NsReader, XmlVersion};

/// A document that is not well-formed XML.
#[derive(Debug, thiserror::Error)]
pub enum XmlError {
    #[error("parsing XML")]
    Parse(#[from] quick_xml::Error),

    #[error("parsing an XML attribute")]
    Attribute(#[from] quick_xml::events::attributes::AttrError),

    #[error("the document has no root element")]
    NoRoot,
}

/// An element with its namespace-resolved name, attributes, and content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    pub namespace: Option<String>,
    /// The local name.
    pub name: String,
    /// The name as written, with its prefix.
    pub qname: String,
    pub attributes: Vec<Attribute>,
    pub children: Vec<Node>,
    /// The bytes of the source from `<` of the start tag to `>` of the end tag.
    pub span: Range<usize>,
    /// The bytes of the source from `<` to `>` of the start tag.
    pub start_tag: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attribute {
    pub namespace: Option<String>,
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Element(Element),
    Text(String),
}

impl Element {
    /// The value of the attribute with this namespace and local name.
    #[must_use]
    pub fn attribute(&self, namespace: Option<&str>, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|attribute| attribute.namespace.as_deref() == namespace && attribute.name == name)
            .map(|attribute| attribute.value.as_str())
    }

    #[must_use]
    pub fn is(&self, namespace: &str, name: &str) -> bool {
        self.namespace.as_deref() == Some(namespace) && self.name == name
    }

    /// The child elements in document order.
    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|node| match node {
            Node::Element(element) => Some(element),
            Node::Text(_) => None,
        })
    }

    /// The child elements with this namespace and local name.
    pub fn elements_named<'a, 'n>(
        &'a self,
        namespace: &'n str,
        name: &'n str,
    ) -> impl Iterator<Item = &'a Element> + use<'a, 'n> {
        self.elements()
            .filter(move |element| element.is(namespace, name))
    }

    #[must_use]
    pub fn element(&self, namespace: &str, name: &str) -> Option<&Element> {
        self.elements_named(namespace, name).next()
    }

    /// Every element of the subtree in document order, this one first.
    #[must_use]
    pub fn descendants(&self) -> Vec<&Element> {
        let mut found = vec![self];
        for element in self.elements() {
            found.extend(element.descendants());
        }
        found
    }

    /// The text of the subtree, concatenated.
    #[must_use]
    pub fn text(&self) -> String {
        let mut text = String::new();
        self.push_text(&mut text);
        text
    }

    /// The text of the subtree with surrounding whitespace removed and inner runs of whitespace
    /// collapsed to one space, or `None` when nothing remains.
    #[must_use]
    pub fn trimmed_text(&self) -> Option<String> {
        let text = self.text().split_whitespace().collect::<Vec<_>>().join(" ");
        (!text.is_empty()).then_some(text)
    }

    fn push_text(&self, text: &mut String) {
        for node in &self.children {
            match node {
                Node::Text(content) => text.push_str(content),
                Node::Element(element) => element.push_text(text),
            }
        }
    }
}

/// Parses `source` and returns its root element. Character references and the five predefined
/// entities are resolved; other entity references are dropped.
///
/// # Errors
///
/// Returns [`XmlError`] when the document is not well-formed or has no root element.
pub fn parse(source: &str) -> Result<Element, XmlError> {
    let mut reader = NsReader::from_str(source);
    let mut open: Vec<Element> = Vec::new();
    loop {
        let start = position(&reader);
        let (namespace, event) = reader.read_resolved_event()?;
        let namespace = bound(&namespace);
        match event {
            Event::Start(tag) => open.push(element(&reader, namespace, &tag, start)?),
            Event::Empty(tag) => {
                let element = element(&reader, namespace, &tag, start)?;
                if let Some(root) = attach(&mut open, element) {
                    return Ok(root);
                }
            }
            Event::End(_) => {
                let Some(mut element) = open.pop() else {
                    return Err(XmlError::NoRoot);
                };
                element.span.end = position(&reader);
                if let Some(root) = attach(&mut open, element) {
                    return Ok(root);
                }
            }
            Event::Text(text) => push_text(&mut open, &text.xml10_content()),
            Event::CData(data) => push_text(&mut open, &data.xml10_content()),
            Event::GeneralRef(reference) => {
                let resolved = match reference.resolve_char_ref()? {
                    Some(character) => Some(character.to_string()),
                    None => resolve_predefined_entity(&reference.xml10_content()).map(String::from),
                };
                if let Some(resolved) = resolved {
                    push_text(&mut open, &resolved);
                }
            }
            Event::Eof => return Err(XmlError::NoRoot),
            Event::Comment(_) | Event::Decl(_) | Event::PI(_) | Event::DocType(_) => {}
        }
    }
}

/// The attributes of a start tag such as `<a x="1" xmlns:y="urn:y">` as written: each qualified
/// name with its value still escaped, in order, namespace declarations included.
///
/// # Errors
///
/// Returns [`XmlError::Attribute`] when an attribute is malformed.
pub fn raw_attributes(start_tag: &str) -> Result<Vec<(String, String)>, XmlError> {
    let content = start_tag
        .trim_start_matches('<')
        .trim_end_matches('>')
        .trim_end_matches('/');
    let name_length = content.find(char::is_whitespace).unwrap_or(content.len());
    let tag = BytesStart::from_content(content, name_length);
    tag.attributes()
        .map(|attribute| {
            let attribute = attribute?;
            Ok((
                attribute.key.as_ref().to_owned(),
                attribute.value.into_owned(),
            ))
        })
        .collect()
}

/// Escapes `text` for element content and attribute values.
#[must_use]
pub fn escape(text: &str) -> String {
    quick_xml::escape::escape(text).into_owned()
}

fn position(reader: &NsReader<&[u8]>) -> usize {
    usize::try_from(reader.buffer_position()).unwrap_or(usize::MAX)
}

fn bound(namespace: &ResolveResult) -> Option<String> {
    match namespace {
        ResolveResult::Bound(namespace) => Some(namespace.as_ref().to_owned()),
        ResolveResult::Unbound | ResolveResult::Unknown(_) => None,
    }
}

fn element(
    reader: &NsReader<&[u8]>,
    namespace: Option<String>,
    tag: &BytesStart,
    start: usize,
) -> Result<Element, XmlError> {
    let mut attributes = Vec::new();
    for attribute in tag.attributes() {
        let attribute = attribute?;
        let key = attribute.key;
        if key.as_namespace_binding().is_some() {
            continue;
        }
        let (attribute_namespace, name) = reader.resolver().resolve_attribute(key);
        attributes.push(Attribute {
            namespace: bound(&attribute_namespace),
            name: name.into_inner().to_owned(),
            value: attribute
                .normalized_value(XmlVersion::Implicit1_0)?
                .into_owned(),
        });
    }
    let end = position(reader);
    Ok(Element {
        namespace,
        name: tag.local_name().into_inner().to_owned(),
        qname: tag.name().as_ref().to_owned(),
        attributes,
        children: Vec::new(),
        span: start..end,
        start_tag: start..end,
    })
}

/// Adds `element` to the innermost open element, or returns it when it is the root.
fn attach(open: &mut [Element], element: Element) -> Option<Element> {
    match open.last_mut() {
        Some(parent) => {
            parent.children.push(Node::Element(element));
            None
        }
        None => Some(element),
    }
}

fn push_text(open: &mut [Element], text: &str) {
    let Some(parent) = open.last_mut() else {
        return;
    };
    if let Some(Node::Text(previous)) = parent.children.last_mut() {
        previous.push_str(text);
    } else {
        parent.children.push(Node::Text(text.to_owned()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DC: &str = "http://purl.org/dc/elements/1.1/";

    #[test]
    fn parse_resolves_namespaces_text_and_spans() {
        let source = r#"<?xml version="1.0"?>
<root xmlns="urn:a" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:x="urn:x">
  <dc:title x:kind="main">A &amp; B &#233;<![CDATA[ <c>]]>&nbsp;</dc:title>
  <empty x:flag="1"/>
</root>"#;
        let root = parse(source).unwrap();
        let title = root.element(DC, "title").unwrap();
        let empty = root.element("urn:a", "empty").unwrap();
        assert_eq!(
            (
                root.namespace.as_deref(),
                title.text(),
                title.attribute(Some("urn:x"), "kind"),
                &source[empty.span.clone()],
                empty.attribute(Some("urn:x"), "flag"),
                root.elements().count(),
            ),
            (
                Some("urn:a"),
                "A & B é <c>".to_owned(),
                Some("main"),
                r#"<empty x:flag="1"/>"#,
                Some("1"),
                2,
            )
        );
        assert_eq!(
            &source[root.span.clone()],
            source
                .trim_start_matches(r#"<?xml version="1.0"?>"#)
                .trim_start()
        );
    }

    #[test]
    fn trimmed_text_collapses_whitespace() {
        let root = parse("<a> x <b>\n y </b>  </a>").unwrap();
        let empty = parse("<a>  </a>").unwrap();
        assert_eq!(
            (root.trimmed_text(), empty.trimmed_text()),
            (Some("x y".to_owned()), None)
        );
    }

    #[test]
    fn raw_attributes_keep_prefixes_declarations_and_escapes() {
        let cases: [(&str, &[(&str, &str)]); 3] = [
            (
                r#"<rdf:Description rdf:about="" xmlns:xmp='urn:x' xmp:Tool="a &amp; b">"#,
                &[
                    ("rdf:about", ""),
                    ("xmlns:xmp", "urn:x"),
                    ("xmp:Tool", "a &amp; b"),
                ],
            ),
            ("<empty/>", &[]),
            ("<a\n  b=\"1\"/>", &[("b", "1")]),
        ];
        for (tag, expected) in cases {
            let expected: Vec<(String, String)> = expected
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect();
            assert_eq!(raw_attributes(tag).unwrap(), expected, "{tag}");
        }
        assert!(raw_attributes("<a b=1>").is_err());
    }

    #[test]
    fn malformed_documents_are_errors() {
        for source in [
            "",
            "<a>",
            "<a></b>",
            "<a x='1' x='2'/>",
            "text only",
            "<a>&#xZZ;</a>",
        ] {
            assert!(parse(source).is_err(), "{source}");
        }
    }
}
