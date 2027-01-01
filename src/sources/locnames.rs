//! The LC Name Authority File through id.loc.gov's suggest service: the authorized form of a
//! name and its URI.

use std::time::Duration;

use serde::Deserialize;

use super::SourceError;
use super::http::Endpoint;

/// id.loc.gov publishes no limit; one request per second.
const INTERVAL: Duration = Duration::from_secs(1);
const SUGGEST_PATH: &str = "/authorities/names/suggest2/";
const COUNT: &str = "5";
/// The RDF type of a name heading, which a name-title heading lacks.
const NAME_TYPE: &str = "Name";

/// A heading of the LC Name Authority File.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameAuthority {
    /// The authorized access point, such as `Spengler, Oswald, 1880-1936`.
    pub label: String,
    pub uri: String,
}

#[derive(Debug)]
pub struct LocNames {
    endpoint: Endpoint,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct SuggestJson {
    hits: Vec<HitJson>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct HitJson {
    a_label: String,
    uri: String,
    more: MoreJson,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct MoreJson {
    rdftypes: Vec<String>,
}

impl LocNames {
    #[must_use]
    pub fn new(client: reqwest::Client, base: &str) -> Self {
        Self {
            endpoint: Endpoint::new(client, base, INTERVAL),
        }
    }

    /// The name headings whose authorized form starts with `name`, such as `Spengler, Oswald`, in
    /// the service's order. Name-title headings, such as a translation of one of the person's
    /// works, are left out.
    ///
    /// # Errors
    ///
    /// Returns [`SourceError`] when the request fails or the response does not decode.
    pub async fn suggest(&self, name: &str) -> Result<Vec<NameAuthority>, SourceError> {
        let found: Option<SuggestJson> = self
            .endpoint
            .json(SUGGEST_PATH, &[("q", name), ("count", COUNT)])
            .await?;
        Ok(found
            .unwrap_or_default()
            .hits
            .into_iter()
            .filter(|hit| {
                !hit.a_label.is_empty()
                    && !hit.uri.is_empty()
                    && hit.more.rdftypes.iter().any(|kind| kind == NAME_TYPE)
            })
            .map(|hit| NameAuthority {
                label: hit.a_label,
                uri: hit.uri,
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use wiremock::matchers::{method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::sources::http::client;
    use crate::sources::testing::fixture;

    #[tokio::test]
    async fn suggest_returns_the_authorized_forms_and_uris() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(SUGGEST_PATH))
            .and(query_param("q", "Spengler, Oswald"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_string(fixture("locnames-suggest-spengler-oswald.json")),
            )
            .mount(&server)
            .await;
        let names = LocNames::new(client(None).unwrap(), &server.uri());
        let hits = names.suggest("Spengler, Oswald").await.unwrap();
        assert_eq!(
            hits,
            [NameAuthority {
                label: "Spengler, Oswald, 1880-1936".into(),
                uri: "http://id.loc.gov/authorities/names/n50021162".into(),
            }]
        );
        assert_eq!(names.suggest("Nobody").await.unwrap(), []);
    }
}
