//! The text of an XHTML content document.

use crate::core::xml::{self, Element, Node, XmlError};

/// The XHTML elements that do not break a line; every other element ends with one.
const INLINE: [&str; 20] = [
    "a", "abbr", "b", "bdi", "bdo", "cite", "code", "dfn", "em", "i", "kbd", "mark", "q", "s",
    "samp", "small", "span", "strong", "sub", "sup",
];

/// The elements whose content is not text.
const SKIPPED: [&str; 3] = ["head", "script", "style"];

/// Returns the text of the document's `body`, or of the whole document when it has none,
/// with a line break after each block element.
pub(super) fn text(document: &str) -> Result<String, XmlError> {
    let root = xml::parse(document)?;
    let body = root
        .descendants()
        .into_iter()
        .find(|element| element.name == "body")
        .unwrap_or(&root);
    let mut text = String::new();
    push(body, &mut text);
    Ok(text)
}

fn push(element: &Element, text: &mut String) {
    for node in &element.children {
        match node {
            Node::Text(content) => text.push_str(content),
            Node::Element(child) if SKIPPED.contains(&child.name.as_str()) => {}
            Node::Element(child) => {
                push(child, text);
                if !INLINE.contains(&child.name.as_str()) && !text.ends_with('\n') {
                    text.push('\n');
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_breaks_lines_after_block_elements_only() {
        let cases = [
            (
                "<html><head><title>x</title></head><body><p>ISBN <span>978</span>-0</p><p>b<br/>c</p></body></html>",
                "ISBN 978-0\nb\nc\n",
            ),
            (
                "<div><style>p {}</style>only<script>x()</script></div>",
                "only",
            ),
            ("<body>plain</body>", "plain"),
        ];
        for (document, expected) in cases {
            assert_eq!(text(document).unwrap(), expected, "{document}");
        }
        assert!(text("<p>unclosed").is_err());
    }
}
