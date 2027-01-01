//! The OPDS 2.0 catalogue at `/opds`: a navigation feed of the recently added publications, the
//! subject tree, the authors, and the forms; publication feeds with acquisition links to
//! `/files/{item}`, in pages; and a search template backed by the full-text search.

mod feed;

use std::fmt::Write as _;

use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use serde::Deserialize;

use self::feed::{FEED_TYPE, Feed, FeedMetadata, Link, PublicationEntry};
use super::AppState;
use super::error::ApiError;
use crate::core::model::agent::AgentId;
use crate::store::publications::{self, Filter};
use crate::store::{self, Page, agents, subjects};

const PAGE_SIZE: u32 = 50;
const ROOT: &str = "/opds";

#[derive(Debug, Deserialize)]
struct PageQuery {
    page: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct SearchQuery {
    query: Option<String>,
    page: Option<u32>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(root))
        .route("/recent", get(recent))
        .route("/search", get(search))
        .route("/subjects", get(subject_tree))
        .route("/subjects/{*key}", get(subject))
        .route("/authors", get(authors))
        .route("/authors/{id}", get(author))
        .route("/forms", get(forms))
        .route("/forms/{key}", get(form))
}

async fn root() -> Response {
    let navigation = vec![
        Link::feed(
            format!("{ROOT}/recent"),
            Some("http://opds-spec.org/sort/new"),
            Some("Recently added"),
        ),
        Link::feed(
            format!("{ROOT}/subjects"),
            Some("subsection"),
            Some("By subject"),
        ),
        Link::feed(
            format!("{ROOT}/authors"),
            Some("subsection"),
            Some("By author"),
        ),
        Link::feed(format!("{ROOT}/forms"), Some("subsection"), Some("By form")),
    ];
    respond(&Feed {
        metadata: titled("folio"),
        links: common_links(ROOT.to_owned()),
        navigation: Some(navigation),
        publications: None,
    })
}

async fn recent(
    State(state): State<AppState>,
    Query(query): Query<PageQuery>,
) -> Result<Response, ApiError> {
    publications_feed(
        &state,
        "Recently added",
        &format!("{ROOT}/recent"),
        Filter::Recent,
        query.page,
        None,
    )
    .await
}

async fn search(
    State(state): State<AppState>,
    Query(query): Query<SearchQuery>,
) -> Result<Response, ApiError> {
    let text = query.query.unwrap_or_default();
    let base = format!("{ROOT}/search?query={}", percent_encode(&text));
    publications_feed(
        &state,
        &format!("Search: {text}"),
        &base,
        Filter::Search(&text),
        query.page,
        None,
    )
    .await
}

async fn subject_tree(State(state): State<AppState>) -> Result<Response, ApiError> {
    let stored = subjects::list(&state.intake.pool).await?;
    let navigation = stored
        .iter()
        .filter(|subject| subject.parent.is_none())
        .map(|subject| subject_link(&subject.key, &subject.label))
        .collect();
    Ok(respond(&Feed {
        metadata: titled("By subject"),
        links: common_links(format!("{ROOT}/subjects")),
        navigation: Some(navigation),
        publications: None,
    }))
}

async fn subject(
    State(state): State<AppState>,
    Path(key): Path<String>,
    Query(query): Query<PageQuery>,
) -> Result<Response, ApiError> {
    let stored = subjects::list(&state.intake.pool).await?;
    let node = stored
        .iter()
        .find(|subject| subject.key == key)
        .ok_or_else(|| ApiError::not_found("the subject"))?;
    let children = stored
        .iter()
        .filter(|subject| subject.parent.as_deref() == Some(key.as_str()))
        .map(|subject| subject_link(&subject.key, &subject.label))
        .collect();
    publications_feed(
        &state,
        &node.label,
        &format!("{ROOT}/subjects/{key}"),
        Filter::Subject(&key),
        query.page,
        Some(children),
    )
    .await
}

async fn authors(
    State(state): State<AppState>,
    Query(query): Query<PageQuery>,
) -> Result<Response, ApiError> {
    let page = query.page.unwrap_or(1).max(1);
    let listed = publications::agents(&state.intake.pool, offset(page), PAGE_SIZE).await?;
    let base = format!("{ROOT}/authors");
    let navigation = listed
        .entries
        .iter()
        .map(|(id, display, _)| Link::feed(format!("{base}/{}", id.0), None, Some(display)))
        .collect();
    Ok(respond(&Feed {
        metadata: paged("By author", page, listed.total),
        links: paged_links(&base, page, listed.total),
        navigation: Some(navigation),
        publications: None,
    }))
}

async fn author(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(query): Query<PageQuery>,
) -> Result<Response, ApiError> {
    let mut conn = store::acquire(&state.intake.pool).await?;
    let agent = agents::get(&mut conn, AgentId(id))
        .await?
        .ok_or_else(|| ApiError::not_found("the author"))?;
    publications_feed(
        &state,
        &agent.display_name,
        &format!("{ROOT}/authors/{id}"),
        Filter::Agent(AgentId(id)),
        query.page,
        None,
    )
    .await
}

async fn forms(State(state): State<AppState>) -> Result<Response, ApiError> {
    let present = publications::forms(&state.intake.pool).await?;
    let navigation = state
        .intake
        .config
        .forms
        .iter()
        .filter(|rule| present.contains(&rule.key))
        .map(|rule| {
            Link::feed(
                format!("{ROOT}/forms/{}", rule.key),
                None,
                Some(&rule.label),
            )
        })
        .collect();
    Ok(respond(&Feed {
        metadata: titled("By form"),
        links: common_links(format!("{ROOT}/forms")),
        navigation: Some(navigation),
        publications: None,
    }))
}

async fn form(
    State(state): State<AppState>,
    Path(key): Path<String>,
    Query(query): Query<PageQuery>,
) -> Result<Response, ApiError> {
    let rule = state
        .intake
        .config
        .forms
        .iter()
        .find(|rule| rule.key == key)
        .ok_or_else(|| ApiError::not_found("the form"))?;
    publications_feed(
        &state,
        &rule.label,
        &format!("{ROOT}/forms/{key}"),
        Filter::Form(&key),
        query.page,
        None,
    )
    .await
}

/// A feed of one page of the publications that `filter` selects, with `navigation` beside them.
async fn publications_feed(
    state: &AppState,
    title: &str,
    base: &str,
    filter: Filter<'_>,
    page: Option<u32>,
    navigation: Option<Vec<Link>>,
) -> Result<Response, ApiError> {
    let page = page.unwrap_or(1).max(1);
    let Page { total, entries } =
        publications::page(&state.intake.pool, filter, offset(page), PAGE_SIZE).await?;
    Ok(respond(&Feed {
        metadata: paged(title, page, total),
        links: paged_links(base, page, total),
        navigation,
        publications: Some(entries.iter().map(PublicationEntry::from).collect()),
    }))
}

fn respond(feed: &Feed) -> Response {
    match serde_json::to_vec(feed) {
        Ok(body) => ([(header::CONTENT_TYPE, FEED_TYPE)], body).into_response(),
        Err(error) => ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &error).into_response(),
    }
}

fn titled(title: &str) -> FeedMetadata {
    FeedMetadata {
        title: title.to_owned(),
        number_of_items: None,
        items_per_page: None,
        current_page: None,
    }
}

fn paged(title: &str, page: u32, total: u32) -> FeedMetadata {
    FeedMetadata {
        number_of_items: Some(total),
        items_per_page: Some(PAGE_SIZE),
        current_page: Some(page),
        ..titled(title)
    }
}

/// The self, start, and search links that every feed carries.
fn common_links(href: String) -> Vec<Link> {
    vec![
        Link::feed(href, Some("self"), None),
        Link::feed(ROOT.to_owned(), Some("start"), None),
        Link {
            href: format!("{ROOT}/search{{?query}}"),
            rel: Some("search".to_owned()),
            media_type: Some(FEED_TYPE.to_owned()),
            title: None,
            templated: true,
        },
    ]
}

/// The common links of page `page` of `base`, with the first, previous, next, and last pages.
fn paged_links(base: &str, page: u32, total: u32) -> Vec<Link> {
    let last = total.div_ceil(PAGE_SIZE).max(1);
    let separator = if base.contains('?') { '&' } else { '?' };
    let href = |number: u32| format!("{base}{separator}page={number}");
    let mut links = common_links(href(page));
    links.push(Link::feed(href(1), Some("first"), None));
    if page > 1 {
        links.push(Link::feed(
            href((page - 1).min(last)),
            Some("previous"),
            None,
        ));
    }
    if page < last {
        links.push(Link::feed(href(page + 1), Some("next"), None));
    }
    links.push(Link::feed(href(last), Some("last"), None));
    links
}

fn subject_link(key: &str, label: &str) -> Link {
    Link::feed(format!("{ROOT}/subjects/{key}"), None, Some(label))
}

fn offset(page: u32) -> u32 {
    (page - 1).saturating_mul(PAGE_SIZE)
}

/// Percent-encodes every byte but the unreserved characters of RFC 3986.
fn percent_encode(text: &str) -> String {
    text.bytes().fold(String::new(), |mut encoded, byte| {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
        encoded
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rels(links: &[Link]) -> Vec<(String, String)> {
        links
            .iter()
            .map(|link| (link.rel.clone().unwrap_or_default(), link.href.clone()))
            .collect()
    }

    #[test]
    fn paging_links_name_the_neighbouring_and_end_pages() {
        type Expected<'a> = &'a [(&'a str, &'a str)];
        let cases: [(u32, u32, Expected); 3] = [
            (
                1,
                120,
                &[
                    ("first", "/r?page=1"),
                    ("next", "/r?page=2"),
                    ("last", "/r?page=3"),
                ],
            ),
            (
                3,
                120,
                &[
                    ("first", "/r?page=1"),
                    ("previous", "/r?page=2"),
                    ("last", "/r?page=3"),
                ],
            ),
            (1, 0, &[("first", "/r?page=1"), ("last", "/r?page=1")]),
        ];
        for (page, total, expected) in cases {
            let links = paged_links("/r", page, total);
            let expected: Vec<(String, String)> = [("self", format!("/r?page={page}"))]
                .into_iter()
                .map(|(rel, href)| (rel.to_owned(), href))
                .chain([
                    ("start".to_owned(), "/opds".to_owned()),
                    ("search".to_owned(), "/opds/search{?query}".to_owned()),
                ])
                .chain(
                    expected
                        .iter()
                        .map(|(rel, href)| ((*rel).to_owned(), (*href).to_owned())),
                )
                .collect();
            assert_eq!(rels(&links), expected, "page {page} of {total}");
        }
    }

    #[test]
    fn a_base_with_a_query_takes_the_page_after_an_ampersand() {
        let links = paged_links("/opds/search?query=a%20b", 1, 1);
        assert_eq!(links[0].href, "/opds/search?query=a%20b&page=1");
    }

    #[test]
    fn percent_encoding_keeps_only_unreserved_characters() {
        assert_eq!(
            percent_encode("Spengler & Co/ü~"),
            "Spengler%20%26%20Co%2F%C3%BC~"
        );
    }
}
