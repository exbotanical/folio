//! The path prefix that a reverse proxy serves folio under, which it names in
//! `X-Forwarded-Prefix`, so that the pages and the OPDS links resolve below it.

use std::convert::Infallible;

use axum::extract::FromRequestParts;
use axum::http::HeaderMap;
use axum::http::request::Parts;

const HEADER: &str = "x-forwarded-prefix";
const MAX_LENGTH: usize = 256;

/// The forwarded path prefix, such as `/folio`, or the empty prefix when a request names none.
/// A prefix is at most 256 characters of segments, each a slash and one or more unreserved URL
/// characters other than `.` and `..`, without a trailing slash; any other header value is
/// ignored.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Prefix(String);

impl Prefix {
    /// The prefix of the one `X-Forwarded-Prefix` header of `headers`, when it is valid.
    #[must_use]
    pub fn from_headers(headers: &HeaderMap) -> Self {
        let mut values = headers.get_all(HEADER).iter();
        let (Some(value), None) = (values.next(), values.next()) else {
            return Self::default();
        };
        match value.to_str() {
            Ok(text) if is_valid(text) => Self(text.to_owned()),
            _ => Self::default(),
        }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Prefix {
    type Rejection = Infallible;

    fn from_request_parts(
        parts: &mut Parts,
        _state: &S,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> + Send {
        std::future::ready(Ok(Self::from_headers(&parts.headers)))
    }
}

fn is_valid(text: &str) -> bool {
    let Some(rest) = text.strip_prefix('/') else {
        return false;
    };
    text.len() <= MAX_LENGTH
        && rest.split('/').all(|segment| {
            !matches!(segment, "" | "." | "..")
                && segment.bytes().all(|byte| {
                    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~')
                })
        })
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    #[test]
    fn only_a_path_of_plain_segments_is_a_prefix() {
        let long = format!("/{}", "a".repeat(MAX_LENGTH));
        let cases: [(&[&str], &str); 14] = [
            (&[], ""),
            (&["/folio"], "/folio"),
            (&["/apps/folio-2.x_~"], "/apps/folio-2.x_~"),
            (&["/folio/"], ""),
            (&["folio"], ""),
            (&["/"], ""),
            (&["//evil.example"], ""),
            (&["/a//b"], ""),
            (&["/a/../b"], ""),
            (&["/."], ""),
            (&["/a\"><script>"], ""),
            (&["/a b"], ""),
            (&[long.as_str()], ""),
            (&["/a", "/b"], ""),
        ];
        for (values, expected) in cases {
            let mut headers = HeaderMap::new();
            for value in values {
                headers.append(HEADER, HeaderValue::from_str(value).unwrap());
            }
            assert_eq!(
                Prefix::from_headers(&headers).as_str(),
                expected,
                "{values:?}"
            );
        }
    }
}
