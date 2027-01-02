//! The title and author that a file's name suggests, for a title search of a file that embeds
//! no title: `Evola, Julius - Revolt Against the Modern World (1995) [z-lib].pdf` suggests the
//! title `Revolt Against the Modern World` by `Evola, Julius`.

const SEPARATOR: &str = " - ";

/// A title to search for, with an author's name when the file name gives one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchTerms {
    pub title: String,
    pub author: Option<String>,
}

/// The search terms of a file name without its extension: bracketed and parenthesised parts
/// are removed and underscores read as spaces; a name of the form `<author> - <title>` gives
/// both, the archive's own naming standard among them; `None` when no title remains.
#[must_use]
pub fn search_terms(stem: &str) -> Option<SearchTerms> {
    let cleaned = without_groups(&stem.replace('_', " "));
    let parts: Vec<String> = cleaned
        .split(SEPARATOR)
        .map(|part| part.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|part| !part.is_empty())
        .collect();
    match parts.as_slice() {
        [] => None,
        [title] => Some(SearchTerms {
            title: title.clone(),
            author: None,
        }),
        [author, title, ..] => Some(SearchTerms {
            title: title.clone(),
            author: Some(author.clone()),
        }),
    }
}

/// The text without the parts in parentheses, brackets, or braces.
fn without_groups(text: &str) -> String {
    let mut depth = 0_usize;
    let mut kept = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ if depth == 0 => kept.push(c),
            _ => {}
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_give_a_title_and_an_author() {
        let terms = |title: &str, author: Option<&str>| {
            Some(SearchTerms {
                title: title.into(),
                author: author.map(Into::into),
            })
        };
        let cases = [
            (
                "Evola, Julius - Revolt Against the Modern World (1995) [z-lib]",
                terms("Revolt Against the Modern World", Some("Evola, Julius")),
            ),
            (
                "Spengler, Oswald - The Decline of the West (1926) - v. 01 [k3f9q2]",
                terms("The Decline of the West", Some("Spengler, Oswald")),
            ),
            ("Greatness_and_Ruin", terms("Greatness and Ruin", None)),
            ("  - Title -  ", terms("Title", None)),
            ("(1995) [scan]", None),
            ("", None),
        ];
        for (stem, expected) in cases {
            assert_eq!(search_terms(stem), expected, "{stem}");
        }
    }
}
