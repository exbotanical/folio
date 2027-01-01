//! ISBN extraction from free text, check-digit validation, and normalisation to ISBN-13.

use std::str::FromStr;

use isbn::{Isbn, Isbn13};

/// The longest run of space-separated groups that one ISBN is printed in, as in
/// `978 0 19 967534 0`.
const MAX_GROUPS: usize = 5;

/// A string that is not a valid ISBN-10 or ISBN-13.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("{input:?} is not a valid ISBN")]
pub struct InvalidIsbn {
    pub input: String,
}

/// Validates an ISBN-10 or ISBN-13, with or without hyphens and spaces, and returns its 13
/// digits. An ISBN-13 must start with the 978 or 979 prefix.
///
/// # Errors
///
/// Returns [`InvalidIsbn`] when the check digit, length, characters, or prefix are invalid.
pub fn normalize(input: &str) -> Result<String, InvalidIsbn> {
    let invalid = || InvalidIsbn {
        input: input.to_owned(),
    };
    let isbn13 = match Isbn::from_str(input).map_err(|_| invalid())? {
        Isbn::_10(isbn10) => Isbn13::from(isbn10),
        Isbn::_13(isbn13) => isbn13,
    };
    let digits = isbn13.to_string();
    if digits.starts_with("978") || digits.starts_with("979") {
        Ok(digits)
    } else {
        Err(invalid())
    }
}

/// Returns each valid ISBN in `text` as 13 digits, in order of first appearance and without
/// repeats. An ISBN is a group of digits and hyphens, or up to five such groups separated by
/// single spaces, whose check digit is valid.
#[must_use]
pub fn extract(text: &str) -> Vec<String> {
    let groups = groups(text);
    let mut found: Vec<String> = Vec::new();
    for start in 0..groups.len() {
        let mut digits = String::new();
        for (offset, group) in groups[start..].iter().take(MAX_GROUPS).enumerate() {
            if offset > 0 && !group.follows_single_space {
                break;
            }
            digits.push_str(&group.digits);
            if digits.len() > 13 {
                break;
            }
            if let Ok(isbn) = normalize(&digits)
                && !found.contains(&isbn)
            {
                found.push(isbn);
            }
        }
    }
    found
}

/// A run of digits, hyphens, and a final `X`, with its hyphens removed.
struct Group {
    digits: String,
    /// The group follows the previous one after exactly one space.
    follows_single_space: bool,
}

fn groups(text: &str) -> Vec<Group> {
    let mut groups = Vec::new();
    let mut current = String::new();
    let mut gap = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let ends_with_x = matches!(c, 'X' | 'x')
            && !current.is_empty()
            && !chars.peek().is_some_and(char::is_ascii_alphanumeric);
        if c.is_ascii_digit() || ends_with_x || (c == '-' && !current.is_empty()) {
            if c != '-' {
                current.push(c.to_ascii_uppercase());
            }
            continue;
        }
        if !current.is_empty() {
            groups.push(Group {
                digits: std::mem::take(&mut current),
                follows_single_space: gap == " ",
            });
            gap.clear();
        }
        gap.push(c);
    }
    if !current.is_empty() {
        groups.push(Group {
            digits: current,
            follows_single_space: gap == " ",
        });
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_returns_thirteen_digits_for_valid_isbns() {
        let cases = [
            ("9780199675340", "9780199675340"),
            ("978-0-19-967534-0", "9780199675340"),
            ("0-19-967534-1", "9780199675340"),
            ("0199675341", "9780199675340"),
            ("0-8044-2957-X", "9780804429573"),
            ("0-8044-2957-x", "9780804429573"),
            ("979-10-90636-07-1", "9791090636071"),
        ];
        for (input, expected) in cases {
            assert_eq!(normalize(input).as_deref(), Ok(expected), "{input}");
        }
    }

    #[test]
    fn normalize_rejects_invalid_isbns() {
        for input in [
            "",
            "9780199675341",
            "0-19-967534-5",
            "019967534",
            "97801996753400",
            "9770199675341",
            "978019967534X",
            "isbn 9780199675340",
        ] {
            assert!(normalize(input).is_err(), "{input}");
        }
    }

    #[test]
    fn extract_finds_valid_isbns_in_text() {
        let cases: [(&str, &[&str]); 9] = [
            ("ISBN 978-0-19-967534-0 (pbk.)", &["9780199675340"]),
            ("ISBN-13: 9780199675340", &["9780199675340"]),
            ("ISBN 0-8044-2957-X.", &["9780804429573"]),
            ("978 0 19 967534 0", &["9780199675340"]),
            ("Spengler - Decline [9780199675340].pdf", &["9780199675340"]),
            (
                "ISBN 0-19-967534-1\nISBN 978-0-19-967534-0\nISBN 0-8044-2957-X",
                &["9780199675340", "9780804429573"],
            ),
            ("ISBN 978-0-19-967534-1", &[]),
            ("Printed in 1926. 2 v. 23 cm.", &[]),
            ("97801996753400", &[]),
        ];
        for (text, expected) in cases {
            assert_eq!(extract(text), expected, "{text}");
        }
    }

    #[test]
    fn extract_does_not_join_groups_across_other_separators() {
        assert_eq!(extract("978 0 19\n967534 0"), Vec::<String>::new());
        assert_eq!(extract("978  0 19 967534 0"), Vec::<String>::new());
    }
}
