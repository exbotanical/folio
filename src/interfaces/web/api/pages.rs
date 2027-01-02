//! The work page: a work with its contributors' names, and each edition with its contributors,
//! parts, and items, each item with its shelf and its latest `KOReader` position.

use std::collections::HashMap;
use std::path::Path;

use serde::Serialize;
use sqlx::SqliteConnection;
use utoipa::ToSchema;

use super::editions::PartView;
use super::items::{ItemView, view_of};
use super::works::{WorkView, view};
use crate::core::model::agent::{Agent, AgentId};
use crate::core::model::contribution::Contribution;
use crate::core::model::edition::{Edition, EditionId};
use crate::core::model::location::{Location, LocationId};
use crate::core::model::role::Role;
use crate::core::model::work::WorkId;
use crate::interfaces::web::error::ApiError;
use crate::store::{agents, editions, items, kosync};

/// A work with everything its page shows.
#[derive(Debug, Serialize, ToSchema)]
pub struct WorkPage {
    #[serde(flatten)]
    pub work: WorkView,
    /// The work's contributors in order, with their names.
    pub contributors: Vec<ContributorView>,
    /// The editions in the order they were stored.
    pub editions: Vec<EditionPage>,
}

/// A contribution with the names of its agent.
#[derive(Debug, Serialize, ToSchema)]
pub struct ContributorView {
    pub agent: AgentId,
    pub role: Role,
    pub display_name: String,
    pub sort_name: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EditionPage {
    pub id: EditionId,
    #[serde(flatten)]
    pub edition: Edition,
    /// The edition's contributors in order, with their names.
    pub contributors: Vec<ContributorView>,
    /// The volumes or issues in order.
    pub parts: Vec<PartView>,
    /// The items in the order they were stored.
    pub items: Vec<ItemPage>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ItemPage {
    #[serde(flatten)]
    pub item: ItemView,
    /// The names of the location and of each location above it, outermost first.
    pub shelf: Vec<String>,
    /// The latest position that a `KOReader` device reported in the item's file.
    pub progress: Option<LatestProgress>,
}

/// A `KOReader` position in a file.
#[derive(Debug, Serialize, ToSchema)]
pub struct LatestProgress {
    pub percentage: f64,
    pub device: String,
    /// Seconds since the Unix epoch.
    pub timestamp: i64,
}

/// The page of the work `id`, or 404 Not Found.
pub(super) async fn page(
    conn: &mut SqliteConnection,
    root: &Path,
    id: WorkId,
) -> Result<WorkPage, ApiError> {
    let work = view(&mut *conn, id).await?;
    let stored_editions = editions::of_work(&mut *conn, id).await?;
    let edition_ids: Vec<EditionId> = stored_editions.iter().map(|(id, _)| *id).collect();
    let mut parts = editions::parts_of(&mut *conn, &edition_ids).await?;
    let stored_items = items::of_editions(&mut *conn, &edition_ids).await?;
    let item_ids: Vec<_> = stored_items.iter().map(|item| item.id.clone()).collect();
    let mut loans = items::loans_of(&mut *conn, &item_ids).await?;
    let documents: Vec<String> = stored_items
        .iter()
        .filter_map(|item| item.file.as_ref().and_then(|file| file.partial_md5.clone()))
        .collect();
    let progress = kosync::latest_of_documents(&mut *conn, &documents).await?;
    let locations: HashMap<LocationId, Location> =
        items::locations(&mut *conn).await?.into_iter().collect();
    let named = work
        .work
        .contributions
        .iter()
        .chain(
            stored_editions
                .iter()
                .flat_map(|(_, edition)| &edition.contributions),
        )
        .copied()
        .collect::<Vec<_>>();
    let people = agents::named(conn, &named).await?;
    let mut pages: Vec<EditionPage> = stored_editions
        .into_iter()
        .map(|(id, edition)| EditionPage {
            id,
            contributors: contributors(&edition.contributions, &people),
            parts: parts
                .remove(&id)
                .unwrap_or_default()
                .into_iter()
                .map(|(id, part)| PartView { id, part })
                .collect(),
            edition,
            items: Vec::new(),
        })
        .collect();
    for stored in stored_items {
        let latest = stored
            .file
            .as_ref()
            .and_then(|file| file.partial_md5.as_ref())
            .and_then(|document| progress.get(document))
            .map(|position| LatestProgress {
                percentage: position.percentage,
                device: position.device.clone(),
                timestamp: position.timestamp,
            });
        let shelf = shelf(stored.location, &locations);
        let item_loans = loans.remove(&stored.id).unwrap_or_default();
        if let Some(edition) = pages.iter_mut().find(|page| page.id == stored.item.edition) {
            edition.items.push(ItemPage {
                item: view_of(root, stored, item_loans),
                shelf,
                progress: latest,
            });
        }
    }
    Ok(WorkPage {
        contributors: contributors(&work.work.contributions, &people),
        work,
        editions: pages,
    })
}

fn contributors(
    contributions: &[Contribution],
    people: &HashMap<AgentId, Agent>,
) -> Vec<ContributorView> {
    contributions
        .iter()
        .filter_map(|contribution| {
            let agent = people.get(&contribution.agent)?;
            Some(ContributorView {
                agent: contribution.agent,
                role: contribution.role,
                display_name: agent.display_name.clone(),
                sort_name: agent.sort_name.clone(),
            })
        })
        .collect()
}

/// The names from the outermost location down to `location`.
fn shelf(location: Option<LocationId>, locations: &HashMap<LocationId, Location>) -> Vec<String> {
    let mut names = Vec::new();
    let mut current = location;
    while let Some(id) = current {
        let Some(found) = locations.get(&id) else {
            break;
        };
        if names.len() > locations.len() {
            break;
        }
        names.push(found.name.clone());
        current = found.parent;
    }
    names.reverse();
    names
}
