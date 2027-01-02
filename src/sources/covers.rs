//! Open Library cover images, each fetched once under the covers limit and kept in a folder, so
//! that the manager app shows covers without requesting images from another site.

use std::fmt::Write;
use std::io;
use std::path::Path;
use std::time::Duration;

use reqwest::StatusCode;
use sha2::{Digest, Sha256};

use super::http::Window;

/// The covers limit: "Currently only 100 requests/IP are allowed for every 5 minutes", with
/// HTTP 403 above it.
const LIMIT: usize = 100;
const PERIOD: Duration = Duration::from_secs(300);
/// The suffix of the file that records a cover that Open Library does not have.
const MISSING: &str = "missing";

/// A cover image and its media type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cover {
    pub bytes: Vec<u8>,
    pub content_type: &'static str,
}

#[derive(Debug)]
pub struct Covers {
    client: reqwest::Client,
    base: String,
    window: Window,
}

/// What a fetch returned.
enum Fetched {
    Image(Cover),
    /// Open Library has no image at the URL.
    Missing,
    /// The request failed, or returned something other than an image; a later request may
    /// succeed.
    Failed,
}

impl Covers {
    /// Fetches the covers under `base` with the shared client.
    #[must_use]
    pub fn new(client: reqwest::Client, base: &str) -> Self {
        Self {
            client,
            base: base.trim_end_matches('/').to_owned(),
            window: Window::new(LIMIT, PERIOD),
        }
    }

    /// The image at `url`, read from the folder `cache`, or else fetched and kept there. `None`
    /// for a URL outside the covers, an image that Open Library does not have, and a fetch that
    /// failed; only the failure is tried again on a later call.
    ///
    /// # Errors
    ///
    /// Returns the I/O error of reading or writing the folder.
    pub async fn get(&self, cache: &Path, url: &str) -> io::Result<Option<Cover>> {
        if !self.serves(url) {
            return Ok(None);
        }
        let file = cache.join(key(url));
        match tokio::fs::read(&file).await {
            Ok(bytes) => {
                return Ok(image_type(&bytes).map(|content_type| Cover {
                    bytes,
                    content_type,
                }));
            }
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            Err(_) => {}
        }
        let missing = file.with_extension(MISSING);
        if tokio::fs::try_exists(&missing).await? {
            return Ok(None);
        }
        match self.fetch(url).await {
            Fetched::Image(cover) => {
                keep(cache, &file, &cover.bytes).await?;
                Ok(Some(cover))
            }
            Fetched::Missing => {
                keep(cache, &missing, &[]).await?;
                Ok(None)
            }
            Fetched::Failed => Ok(None),
        }
    }

    /// Whether `url` is a path under the covers' base URL.
    fn serves(&self, url: &str) -> bool {
        url.strip_prefix(&self.base)
            .is_some_and(|path| path.starts_with('/'))
    }

    async fn fetch(&self, url: &str) -> Fetched {
        let response = match self.window.run(self.client.get(url).send()).await {
            Ok(response) => response,
            Err(error) => {
                tracing::warn!(url, %error, "the cover request failed");
                return Fetched::Failed;
            }
        };
        match response.status() {
            StatusCode::NOT_FOUND => return Fetched::Missing,
            status if !status.is_success() => {
                tracing::warn!(url, %status, "the cover request failed");
                return Fetched::Failed;
            }
            _ => {}
        }
        match response.bytes().await {
            Ok(bytes) => match image_type(&bytes) {
                Some(content_type) => Fetched::Image(Cover {
                    bytes: bytes.to_vec(),
                    content_type,
                }),
                None => Fetched::Failed,
            },
            Err(error) => {
                tracing::warn!(url, %error, "reading the cover failed");
                Fetched::Failed
            }
        }
    }
}

/// The key of the cached file of `url`: the lowercase hexadecimal SHA-256 of the URL.
#[must_use]
pub fn key(url: &str) -> String {
    let digest = Sha256::digest(url.as_bytes());
    digest.iter().fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    })
}

/// The kept image of the cache key `key` in the folder `cache`, without a fetch. `None` for a
/// key that is not 64 lowercase hexadecimal digits, and for an image that is not kept.
///
/// # Errors
///
/// Returns the I/O error of reading the folder.
pub async fn cached(cache: &Path, key: &str) -> io::Result<Option<Cover>> {
    let is_key = key.len() == 64
        && key
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    if !is_key {
        return Ok(None);
    }
    match tokio::fs::read(cache.join(key)).await {
        Ok(bytes) => Ok(image_type(&bytes).map(|content_type| Cover {
            bytes,
            content_type,
        })),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Writes the file through a temporary file in the folder, so that a reader never sees part of
/// it.
async fn keep(cache: &Path, file: &Path, bytes: &[u8]) -> io::Result<()> {
    tokio::fs::create_dir_all(cache).await?;
    let (cache, file, bytes) = (cache.to_owned(), file.to_owned(), bytes.to_vec());
    tokio::task::spawn_blocking(move || {
        let mut temporary = tempfile::NamedTempFile::new_in(&cache)?;
        io::Write::write_all(&mut temporary, &bytes)?;
        temporary
            .persist(&file)
            .map(drop)
            .map_err(|error| error.error)
    })
    .await
    .map_err(io::Error::other)?
}

/// The media type of an image by its leading bytes: JPEG, PNG, GIF, or WebP.
pub(crate) fn image_type(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("image/webp"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;

    const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F'];

    async fn server() -> MockServer {
        let server = MockServer::start().await;
        let routes: [(&str, ResponseTemplate); 4] = [
            (
                "/b/id/1-L.jpg",
                ResponseTemplate::new(200).set_body_bytes(JPEG),
            ),
            ("/b/id/2-L.jpg", ResponseTemplate::new(404)),
            ("/b/id/3-L.jpg", ResponseTemplate::new(403)),
            (
                "/b/id/4-L.jpg",
                ResponseTemplate::new(200).set_body_string("<html>"),
            ),
        ];
        for (route, response) in routes {
            Mock::given(method("GET"))
                .and(path(route))
                .respond_with(response)
                .mount(&server)
                .await;
        }
        server
    }

    #[tokio::test]
    async fn a_cover_is_fetched_once_and_then_read_from_the_folder() {
        let server = server().await;
        let cache = tempfile::tempdir().unwrap();
        let covers = Covers::new(reqwest::Client::new(), &server.uri());
        let url = format!("{}/b/id/1-L.jpg", server.uri());
        let jpeg = Some(Cover {
            bytes: JPEG.to_vec(),
            content_type: "image/jpeg",
        });
        let first = covers.get(cache.path(), &url).await.unwrap();
        let second = covers.get(cache.path(), &url).await.unwrap();
        let requests = server.received_requests().await.unwrap().len();
        assert_eq!((first, second, requests), (jpeg.clone(), jpeg, 1));
    }

    #[tokio::test]
    async fn absent_failed_and_foreign_covers_are_none_and_only_failures_are_tried_again() {
        let server = server().await;
        let cache = tempfile::tempdir().unwrap();
        let covers = Covers::new(reqwest::Client::new(), &server.uri());
        let urls = [
            format!("{}/b/id/2-L.jpg", server.uri()),
            format!("{}/b/id/3-L.jpg", server.uri()),
            format!("{}/b/id/4-L.jpg", server.uri()),
            "https://elsewhere.test/b/id/1-L.jpg".to_owned(),
            format!("{}.evil.test/b/id/1-L.jpg", server.uri()),
        ];
        for _ in 0..2 {
            for url in &urls {
                assert_eq!(covers.get(cache.path(), url).await.unwrap(), None, "{url}");
            }
        }
        let mut requested: Vec<String> = server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .map(|request| request.url.path().to_owned())
            .collect();
        requested.sort();
        assert_eq!(
            requested,
            [
                "/b/id/2-L.jpg",
                "/b/id/3-L.jpg",
                "/b/id/3-L.jpg",
                "/b/id/4-L.jpg",
                "/b/id/4-L.jpg",
            ]
        );
    }

    #[tokio::test]
    async fn an_unreachable_server_is_a_failed_fetch() {
        let closed = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let cache = tempfile::tempdir().unwrap();
        let base = format!("http://{closed}");
        let covers = Covers::new(reqwest::Client::new(), &base);
        let cover = covers
            .get(cache.path(), &format!("{base}/b/id/1-L.jpg"))
            .await
            .unwrap();
        assert_eq!(cover, None);
    }

    #[test]
    fn image_types_are_read_from_the_leading_bytes() {
        let cases: [(&[u8], Option<&str>); 5] = [
            (JPEG, Some("image/jpeg")),
            (b"\x89PNG\r\n", Some("image/png")),
            (b"GIF89a", Some("image/gif")),
            (b"RIFF\0\0\0\0WEBPVP8 ", Some("image/webp")),
            (b"<html>", None),
        ];
        for (bytes, expected) in cases {
            assert_eq!(image_type(bytes), expected, "{bytes:?}");
        }
    }
}
