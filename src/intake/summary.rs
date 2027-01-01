//! The summary of an ISBN that fills the capture form: the top candidate that the sources return
//! for it, with its cover kept in the cover folder.

use serde::Serialize;
use utoipa::ToSchema;

use super::Intake;
use super::capture::CaptureError;
use super::identify::lookup;
use super::identify::score::rank;
use super::proposal::{Draft, ItemDraft};
use crate::core::isbn;
use crate::core::model::edition::{Identifier, IdentifierScheme};
use crate::core::model::item::ItemKind;
use crate::core::report::report;
use crate::formats::Metadata;
use crate::sources::covers;

/// What the sources record for an ISBN.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct IsbnSummary {
    /// The ISBN as 13 digits.
    pub isbn: String,
    /// The edition's title proper.
    pub title: String,
    pub subtitle: Option<String>,
    /// The names of the work's authors in order, as the source gives them.
    pub creators: Vec<String>,
    pub publisher: Option<String>,
    pub year: Option<i32>,
    /// The key of the cover in the cover folder, which `/api/covers/{key}` serves; absent when
    /// Open Library has no cover or its fetch failed.
    pub cover: Option<String>,
}

/// The summary of the top candidate for `isbn`, or `None` when no source knows the ISBN.
///
/// # Errors
///
/// Returns [`CaptureError::Isbn`] for an invalid ISBN, and [`CaptureError::Lookup`] when every
/// lookup failed.
pub async fn summarize(intake: &Intake, isbn: &str) -> Result<Option<IsbnSummary>, CaptureError> {
    let isbn = isbn::normalize(isbn).map_err(|_| CaptureError::Isbn {
        isbn: isbn.to_owned(),
    })?;
    let isbns = [isbn.clone()];
    let found = lookup::by_isbns(&intake.sources, &isbns).await;
    if found.candidates.is_empty() && !found.errors.is_empty() {
        return Err(CaptureError::Lookup {
            errors: found.errors.join("; "),
        });
    }
    let embedded = Metadata {
        identifiers: vec![Identifier {
            scheme: IdentifierScheme::Isbn13,
            value: isbn.clone(),
        }],
        ..Metadata::default()
    };
    let Some((top, _)) = rank(found.candidates, &embedded, &isbns).into_iter().next() else {
        return Ok(None);
    };
    let draft = Draft::from_candidate(&top, ItemDraft::new(ItemKind::Physical));
    let cover = keep_cover(intake, draft.edition.cover_url.as_deref()).await;
    let edition = draft.edition;
    Ok(Some(IsbnSummary {
        isbn,
        title: edition.title_proper,
        subtitle: edition.subtitle,
        creators: draft
            .work
            .contributors
            .into_iter()
            .map(|person| person.name)
            .collect(),
        publisher: edition.publisher,
        year: edition.year,
        cover,
    }))
}

/// Fetches the cover at `url` into the cover folder and returns its key, or `None` when it
/// cannot be kept.
async fn keep_cover(intake: &Intake, url: Option<&str>) -> Option<String> {
    let url = url?;
    let covers = intake.sources.covers.as_ref()?;
    match covers.get(&intake.config.archive.covers, url).await {
        Ok(Some(_)) => Some(covers::key(url)),
        Ok(None) => None,
        Err(error) => {
            let error = report(&error);
            tracing::warn!(url, %error, "keeping the cover failed");
            None
        }
    }
}
