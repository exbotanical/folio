//! The HTTP client that every source shares: a descriptive User-Agent, timeouts, and a minimum
//! interval between the requests to each source.

use std::collections::VecDeque;
use std::future::Future;
use std::time::Duration;

use reqwest::StatusCode;
use reqwest::header::ACCEPT;
use serde::de::DeserializeOwned;
use tokio::sync::Mutex;
use tokio::time::Instant;

use super::SourceError;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// The User-Agent: the program, its version, its repository, and the configured contact.
#[must_use]
pub fn user_agent(contact: Option<&str>) -> String {
    let program = format!(
        "{}/{} (+{}",
        env!("CARGO_PKG_NAME"),
        env!("CARGO_PKG_VERSION"),
        env!("CARGO_PKG_REPOSITORY")
    );
    match contact {
        Some(contact) => format!("{program}; {contact})"),
        None => format!("{program})"),
    }
}

/// Builds the shared client.
///
/// # Errors
///
/// Returns [`SourceError::Client`] when the TLS backend cannot be initialised.
pub fn client(contact: Option<&str>) -> Result<reqwest::Client, SourceError> {
    reqwest::Client::builder()
        .user_agent(user_agent(contact))
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(REQUEST_TIMEOUT)
        .build()
        .map_err(SourceError::Client)
}

/// Runs one request at a time and starts each at least `interval` after the previous one
/// started.
#[derive(Debug)]
pub struct Throttle {
    interval: Duration,
    next: Mutex<Option<Instant>>,
}

impl Throttle {
    #[must_use]
    pub fn new(interval: Duration) -> Self {
        Self {
            interval,
            next: Mutex::new(None),
        }
    }

    pub async fn run<T>(&self, request: impl Future<Output = T>) -> T {
        let mut next = self.next.lock().await;
        if let Some(start) = *next {
            tokio::time::sleep_until(start).await;
        }
        *next = Some(Instant::now() + self.interval);
        request.await
    }
}

/// Starts at most `limit` requests in any `period`, waiting for the oldest start to leave the
/// period when the limit is reached; requests may overlap.
#[derive(Debug)]
pub struct Window {
    limit: usize,
    period: Duration,
    starts: Mutex<VecDeque<Instant>>,
}

impl Window {
    #[must_use]
    pub fn new(limit: usize, period: Duration) -> Self {
        Self {
            limit,
            period,
            starts: Mutex::new(VecDeque::with_capacity(limit)),
        }
    }

    pub async fn run<T>(&self, request: impl Future<Output = T>) -> T {
        {
            let mut starts = self.starts.lock().await;
            if starts.len() >= self.limit
                && let Some(oldest) = starts.pop_front()
            {
                tokio::time::sleep_until(oldest + self.period).await;
            }
            starts.push_back(Instant::now());
        }
        request.await
    }
}

/// One source's base URL, client, and throttle.
#[derive(Debug)]
pub struct Endpoint {
    client: reqwest::Client,
    base: String,
    throttle: Throttle,
}

impl Endpoint {
    #[must_use]
    pub fn new(client: reqwest::Client, base: &str, interval: Duration) -> Self {
        Self {
            client,
            base: base.trim_end_matches('/').to_owned(),
            throttle: Throttle::new(interval),
        }
    }

    #[must_use]
    pub fn base(&self) -> &str {
        &self.base
    }

    /// Requests `path` under the base URL and returns the body, or `None` for HTTP 404.
    /// Redirects are followed.
    ///
    /// # Errors
    ///
    /// Returns [`SourceError::Request`] when the request fails and [`SourceError::Status`] for a
    /// status other than success or 404.
    pub async fn text(
        &self,
        path: &str,
        query: &[(&str, &str)],
        accept: &str,
    ) -> Result<Option<String>, SourceError> {
        let url = format!("{}{path}", self.base);
        let request = self
            .client
            .get(&url)
            .query(query)
            .header(ACCEPT, accept)
            .send();
        let failed = |source| SourceError::Request {
            url: url.clone(),
            source,
        };
        let response = self.throttle.run(request).await.map_err(failed)?;
        match response.status() {
            StatusCode::NOT_FOUND => Ok(None),
            status if status.is_success() => Ok(Some(response.text().await.map_err(failed)?)),
            status => Err(SourceError::Status {
                url,
                status: status.as_u16(),
            }),
        }
    }

    /// Requests `path` and decodes its JSON body, or returns `None` for HTTP 404.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`Endpoint::text`], and [`SourceError::Json`] when the body does not
    /// decode.
    pub async fn json<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<Option<T>, SourceError> {
        let Some(body) = self.text(path, query, "application/json").await? else {
            return Ok(None);
        };
        serde_json::from_str(&body)
            .map(Some)
            .map_err(|source| SourceError::Json {
                url: format!("{}{path}", self.base),
                source,
            })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use wiremock::matchers::{header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;

    #[test]
    fn the_user_agent_names_the_program_and_the_contact() {
        let version = env!("CARGO_PKG_VERSION");
        assert_eq!(
            (user_agent(None), user_agent(Some("someone@example.org"))),
            (
                format!("folio/{version} (+https://github.com/exbotanical/folio)"),
                format!(
                    "folio/{version} (+https://github.com/exbotanical/folio; someone@example.org)"
                ),
            )
        );
    }

    #[tokio::test(start_paused = true)]
    async fn requests_start_at_least_one_interval_apart_and_one_at_a_time() {
        let throttle = Arc::new(Throttle::new(Duration::from_millis(500)));
        let origin = Instant::now();
        let tasks: Vec<_> = (0..4)
            .map(|_| {
                let throttle = Arc::clone(&throttle);
                tokio::spawn(async move {
                    throttle
                        .run(async {
                            let started = Instant::now();
                            tokio::time::sleep(Duration::from_millis(50)).await;
                            (started, Instant::now())
                        })
                        .await
                })
            })
            .collect();
        let mut spans = Vec::new();
        for task in tasks {
            spans.push(task.await.unwrap());
        }
        spans.sort();
        let starts: Vec<u128> = spans
            .iter()
            .map(|(start, _)| start.duration_since(origin).as_millis())
            .collect();
        assert_eq!(starts, [0, 500, 1000, 1500]);
        assert!(spans.windows(2).all(|pair| pair[0].1 <= pair[1].0));
    }

    #[tokio::test(start_paused = true)]
    async fn a_window_starts_at_most_its_limit_in_any_period() {
        let window = Window::new(2, Duration::from_secs(10));
        let origin = Instant::now();
        let mut starts = Vec::new();
        for pause in [0, 1, 0, 20, 0, 0] {
            tokio::time::sleep(Duration::from_secs(pause)).await;
            starts.push(window.run(async { origin.elapsed().as_secs() }).await);
        }
        assert_eq!(starts, [0, 1, 10, 30, 30, 40]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_request_after_a_pause_starts_at_once() {
        let throttle = Throttle::new(Duration::from_secs(1));
        throttle.run(async {}).await;
        tokio::time::sleep(Duration::from_secs(5)).await;
        let before = Instant::now();
        throttle.run(async {}).await;
        assert_eq!(before.elapsed(), Duration::ZERO);
    }

    #[tokio::test]
    async fn responses_map_to_bodies_absences_and_typed_errors() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/ok"))
            .and(query_param("q", "a b"))
            .and(header("accept", "application/json"))
            .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"n":1}"#))
            .mount(&server)
            .await;
        Mock::given(path("/bad-json"))
            .respond_with(ResponseTemplate::new(200).set_body_string("not json"))
            .mount(&server)
            .await;
        Mock::given(path("/error"))
            .respond_with(ResponseTemplate::new(503))
            .mount(&server)
            .await;
        let endpoint = Endpoint::new(
            client(None).unwrap(),
            &format!("{}/", server.uri()),
            Duration::ZERO,
        );

        let ok: Option<serde_json::Value> = endpoint.json("/ok", &[("q", "a b")]).await.unwrap();
        let missing: Option<serde_json::Value> = endpoint.json("/missing", &[]).await.unwrap();
        assert_eq!((ok, missing), (Some(serde_json::json!({"n": 1})), None));
        assert!(matches!(
            endpoint.json::<serde_json::Value>("/bad-json", &[]).await,
            Err(SourceError::Json { .. })
        ));
        assert!(matches!(
            endpoint.text("/error", &[], "*/*").await,
            Err(SourceError::Status { status: 503, .. })
        ));
        let closed = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let unreachable = Endpoint::new(
            client(None).unwrap(),
            &format!("http://{closed}"),
            Duration::ZERO,
        );
        assert!(matches!(
            unreachable.text("/", &[], "*/*").await,
            Err(SourceError::Request { .. })
        ));
    }
}
