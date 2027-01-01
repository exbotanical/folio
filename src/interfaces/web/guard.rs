//! The checks that keep other sites from driving folio through a browser: a Host check on every
//! route against DNS rebinding, and an Origin check on every state-changing request against
//! cross-site requests.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use tower_http::csrf::CsrfLayer;

/// The names that always reach a listener: the loopback names.
const LOOPBACK_HOSTS: [&str; 3] = ["localhost", "127.0.0.1", "[::1]"];

/// The host names that the `Host` header of a request to one listener may carry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllowedHosts(Vec<String>);

impl AllowedHosts {
    /// The loopback names, the listener's own address unless it is unspecified, and the
    /// configured names.
    #[must_use]
    pub fn new(listener: SocketAddr, configured: &[String]) -> Self {
        let own = (!listener.ip().is_unspecified()).then(|| match listener {
            SocketAddr::V4(address) => address.ip().to_string(),
            SocketAddr::V6(address) => format!("[{}]", address.ip()),
        });
        let names = LOOPBACK_HOSTS
            .iter()
            .map(|name| (*name).to_owned())
            .chain(own)
            .chain(configured.iter().cloned())
            .map(|name| name.to_ascii_lowercase())
            .collect();
        Self(names)
    }

    /// Whether `headers` has exactly one `Host` header whose name, without its port, is allowed.
    fn admits(&self, headers: &HeaderMap) -> bool {
        let mut values = headers.get_all(header::HOST).iter();
        let (Some(value), None) = (values.next(), values.next()) else {
            return false;
        };
        let Ok(value) = value.to_str() else {
            return false;
        };
        let name = host_name(value).to_ascii_lowercase();
        self.0.contains(&name)
    }
}

/// Answers 421 Misdirected Request unless the Host header names an allowed host.
pub async fn require_host(
    State(allowed): State<Arc<AllowedHosts>>,
    request: Request,
    next: Next,
) -> Response {
    if allowed.admits(request.headers()) {
        next.run(request).await
    } else {
        StatusCode::MISDIRECTED_REQUEST.into_response()
    }
}

/// Answers 403 Forbidden to a state-changing request that a browser sends from another origin,
/// judged by `Sec-Fetch-Site` and by `Origin` against `Host`. A request without either header,
/// such as one from `KOReader` or a command-line client, is not a cross-site browser request
/// and passes.
pub fn cross_origin() -> CsrfLayer {
    CsrfLayer::new()
}

/// The name of a `Host` value without its port: `[::1]` of `[::1]:8350`, `books` of `books:80`.
fn host_name(value: &str) -> &str {
    if value.starts_with('[') {
        return value.find(']').map_or(value, |end| &value[..=end]);
    }
    value.rsplit_once(':').map_or(value, |(name, _)| name)
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    fn headers(values: &[&str]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for value in values {
            headers.append(header::HOST, HeaderValue::from_str(value).unwrap());
        }
        headers
    }

    #[test]
    fn hosts_are_the_loopback_names_the_listener_and_the_configured_names() {
        let configured = ["Books.Example".to_owned()];
        let specific = AllowedHosts::new("192.0.2.10:8351".parse().unwrap(), &configured);
        let unspecified = AllowedHosts::new("0.0.0.0:8350".parse().unwrap(), &[]);
        let cases: [(&AllowedHosts, &[&str], bool); 12] = [
            (&specific, &["localhost:8351"], true),
            (&specific, &["127.0.0.1"], true),
            (&specific, &["[::1]:8351"], true),
            (&specific, &["192.0.2.10"], true),
            (&specific, &["books.example"], true),
            (&specific, &["BOOKS.EXAMPLE:443"], true),
            (&specific, &["evil.example"], false),
            (&specific, &["books.example.evil.example"], false),
            (&specific, &[], false),
            (&specific, &["localhost", "localhost"], false),
            (&unspecified, &["0.0.0.0:8350"], false),
            (&unspecified, &["localhost:8350"], true),
        ];
        for (allowed, values, expected) in cases {
            assert_eq!(allowed.admits(&headers(values)), expected, "{values:?}");
        }
    }

    #[test]
    fn an_ipv6_listener_admits_its_bracketed_address() {
        let allowed = AllowedHosts::new("[fd00::22]:8351".parse().unwrap(), &[]);
        assert!(allowed.admits(&headers(&["[fd00::22]:8351"])));
    }
}
