//! The OPDS 2.0 feed model (<https://specs.opds.io/opds-2.0>), which builds on the Readium Web
//! Publication Manifest: feeds of navigation links and of publications, with paging links.

use std::collections::BTreeMap;

use serde::Serialize;
use time::format_description::well_known::Rfc3339;

use crate::core::model::edition::IdentifierScheme;
use crate::core::model::role::Role;
use crate::formats::format_identifier;
use crate::store::publications::Publication;

pub const FEED_TYPE: &str = "application/opds+json";

/// The OPDS 1.x form of the open-access acquisition relation. OPDS 2.0 accepts it beside the
/// short `download`, and readers whose OPDS support began with 1.x recognise only this form.
const ACQUISITION: &str = "http://opds-spec.org/acquisition/open-access";

const BOOK: &str = "http://schema.org/Book";

/// A feed: its metadata and links, with navigation links, publications, or both.
#[derive(Debug, Serialize)]
pub struct Feed {
    pub metadata: FeedMetadata,
    pub links: Vec<Link>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub navigation: Option<Vec<Link>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub publications: Option<Vec<PublicationEntry>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedMetadata {
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number_of_items: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub items_per_page: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_page: Option<u32>,
}

/// A Link Object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Link {
    pub href: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rel: Option<String>,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub media_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub templated: bool,
}

impl Link {
    /// A link to another feed.
    pub fn feed(href: String, rel: Option<&str>, title: Option<&str>) -> Self {
        Self {
            href,
            rel: rel.map(str::to_owned),
            media_type: Some(FEED_TYPE.to_owned()),
            title: title.map(str::to_owned),
            templated: false,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct PublicationEntry {
    pub metadata: PublicationMetadata,
    pub links: Vec<Link>,
    /// The cover of the edition, when one is known.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<Link>,
}

/// The metadata of a publication; properties without a value are left out, as OPDS 2.0 asks.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicationMetadata {
    #[serde(rename = "@type")]
    pub kind: &'static str,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub identifier: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub publisher: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub published: Option<String>,
    pub modified: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub belongs_to: Option<BelongsTo>,
    /// The contributors by the Readium role key, such as `author` or `translator`.
    #[serde(flatten)]
    pub contributors: BTreeMap<&'static str, Vec<ContributorObject>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContributorObject {
    pub name: String,
    pub sort_as: String,
}

#[derive(Debug, Serialize)]
pub struct BelongsTo {
    pub series: SeriesObject,
}

#[derive(Debug, Serialize)]
pub struct SeriesObject {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<f64>,
}

impl PublicationEntry {
    /// The entry of `publication`, whose acquisition links are under `files`. Its title is the
    /// work's preferred title, with the edition's subtitle when that title is the edition's.
    pub fn new(publication: &Publication, files: &str) -> Self {
        let edition = &publication.edition;
        let preferred = &publication.work.preferred_title;
        let title = match &publication.part {
            Some(part) => format!("{preferred} ({})", part.designation),
            None => preferred.clone(),
        };
        let subtitle = edition
            .subtitle
            .clone()
            .filter(|_| *preferred == edition.title_proper);
        let identifier = edition
            .identifiers
            .iter()
            .find(|identifier| identifier.scheme == IdentifierScheme::Isbn13)
            .or_else(|| edition.identifiers.first())
            .map(format_identifier);
        let mut contributors: BTreeMap<&'static str, Vec<ContributorObject>> = BTreeMap::new();
        for (role, agent) in &publication.contributors {
            contributors
                .entry(role_key(*role))
                .or_default()
                .push(ContributorObject {
                    name: agent.display_name.clone(),
                    sort_as: agent.sort_name.clone(),
                });
        }
        let links = publication
            .files
            .iter()
            .map(|(item, format)| Link {
                href: format!("{files}/{}", item.0),
                rel: Some(ACQUISITION.to_owned()),
                media_type: Some(media_type(format).to_owned()),
                title: Some(format.to_uppercase()),
                templated: false,
            })
            .collect();
        let images = edition
            .cover_url
            .iter()
            .map(|href| Link {
                href: href.clone(),
                rel: None,
                media_type: image_type(href).map(str::to_owned),
                title: None,
                templated: false,
            })
            .collect();
        Self {
            metadata: PublicationMetadata {
                kind: BOOK,
                title,
                subtitle,
                identifier,
                language: edition.language.clone(),
                publisher: edition.publisher.clone(),
                published: edition.year.map(|year| year.to_string()),
                modified: publication.modified.format(&Rfc3339).unwrap_or_default(),
                belongs_to: edition.series_title.clone().map(|name| BelongsTo {
                    series: SeriesObject {
                        name,
                        position: edition
                            .series_number
                            .as_deref()
                            .and_then(|number| number.trim().parse().ok()),
                    },
                }),
                contributors,
            },
            links,
            images,
        }
    }
}

/// The media type of a format's files.
pub fn media_type(format: &str) -> &'static str {
    match format {
        "epub" => "application/epub+zip",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    }
}

/// The media type of an image by the extension of its URL's path.
fn image_type(href: &str) -> Option<&'static str> {
    let path = href.split(['?', '#']).next().unwrap_or_default();
    let extension = path.rsplit_once('.')?.1.to_ascii_lowercase();
    match extension.as_str() {
        "jpg" | "jpeg" => Some("image/jpeg"),
        "png" => Some("image/png"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        "avif" => Some("image/avif"),
        _ => None,
    }
}

/// The Readium Web Publication Manifest contributor key of a role; roles that it has no key
/// for are `contributor`.
fn role_key(role: Role) -> &'static str {
    match role {
        Role::Author => "author",
        Role::Translator => "translator",
        Role::Editor | Role::EditorOfCompilation => "editor",
        Role::Illustrator => "illustrator",
        Role::Penciller => "penciler",
        Role::Inker => "inker",
        Role::Colorist => "colorist",
        Role::Letterer => "letterer",
        Role::Narrator => "narrator",
        Role::AttributedName
        | Role::DubiousAuthor
        | Role::Compiler
        | Role::Abridger
        | Role::WriterOfIntroduction
        | Role::WriterOfPreface
        | Role::WriterOfForeword
        | Role::WriterOfAfterword
        | Role::FormerOwner => "contributor",
    }
}
