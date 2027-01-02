use axum::Json;
use axum::extract::{Path, Query, State};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use super::page::{PageView, limit};
use crate::core::model::agent::AgentId;
use crate::core::model::edition::EditionId;
use crate::core::model::library::{Axis, Badge, Holding, Order, Sort};
use crate::core::model::location::LocationId;
use crate::core::model::work::{ReadingStatus, WorkId};
use crate::interfaces::web::AppState;
use crate::interfaces::web::error::{ApiError, ErrorBody};
use crate::store::library::{self, Filters, Node, Row, Tree};

/// The filters of the shelf view; each one that is present narrows the works.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct LibraryFilters {
    /// A subject key; the works assigned it or one of its descendants.
    subject: Option<String>,
    /// A form key.
    form: Option<String>,
    /// Words that the names of a contributor in any role, of the work or of an edition, contain
    /// as word prefixes.
    contributor: Option<String>,
    /// The language code of an edition, such as `ger`.
    language: Option<String>,
    /// The first year of the range that an edition's year falls in.
    year_from: Option<i32>,
    /// The last year of that range.
    year_to: Option<i32>,
    holding: Option<Holding>,
    /// A location id; the works with a copy shelved there or in a location under it.
    location: Option<LocationId>,
    /// The value of the `condition` field of a physical copy.
    condition: Option<String>,
    /// Whether a copy of the work is on loan.
    on_loan: Option<bool>,
    reading: Option<ReadingStatus>,
    /// Whether the work's form is the fallback that the rules chose without a classification
    /// behind it.
    form_unverified: Option<bool>,
    /// Words that the work's titles, its editions' titles, or its contributors' names contain as
    /// word prefixes.
    q: Option<String>,
}

/// The node whose works to list, the order, and the page.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ShelfQuery {
    /// The axis of `node`.
    axis: Option<Axis>,
    /// The subject key, agent id, form key, or location id of a node of `axis`.
    node: Option<String>,
    /// Lists the works without a subject; the axis is `subject` and `node` is absent.
    #[serde(default)]
    unsorted: bool,
    /// `title` when absent.
    #[serde(default)]
    sort: Sort,
    /// `asc` when absent.
    #[serde(default)]
    order: Order,
    /// The count of works to skip; 0 when absent.
    #[serde(default)]
    offset: u32,
    /// The most works to return, at most 200; 50 when absent.
    limit: Option<u32>,
}

/// A work as the shelf view lists it.
#[derive(Debug, Serialize, ToSchema)]
pub struct LibraryRow {
    pub id: WorkId,
    /// The preferred title.
    pub title: String,
    /// The display name of the first author.
    pub author: Option<String>,
    /// The earliest year of the work's editions.
    pub year: Option<i32>,
    /// The form key.
    pub form: Option<String>,
    /// The edition whose cover `/api/editions/{id}/cover` serves.
    pub cover: Option<EditionId>,
    /// The kinds of copy that the work is owned in, and whether one is on loan.
    pub badges: Vec<Badge>,
}

/// The nodes of an axis in display order, each parent before its children.
#[derive(Debug, Serialize, ToSchema)]
pub struct LibraryTree {
    pub nodes: Vec<LibraryNode>,
    /// The count of works without a subject; present on the subject axis.
    pub unsorted: Option<u32>,
}

/// A node with the count of the works under it that the filters select.
#[derive(Debug, Serialize, ToSchema)]
pub struct LibraryNode {
    /// The subject key, agent id, form key, or location id.
    pub id: String,
    pub label: String,
    pub parent: Option<String>,
    pub count: u32,
}

/// Lists the works under a node of an axis that the filters and the search select.
#[utoipa::path(
    get,
    operation_id = "listLibraryWorks",
    path = "/api/library/works",
    tag = "catalogue",
    params(LibraryFilters, ShelfQuery),
    responses(
        (status = OK, body = PageView<LibraryRow>),
        (status = BAD_REQUEST, body = ErrorBody, description = "The node is not a node of the axis"),
    )
)]
pub async fn works(
    State(state): State<AppState>,
    Query(filters): Query<LibraryFilters>,
    Query(shelf): Query<ShelfQuery>,
) -> Result<Json<PageView<LibraryRow>>, ApiError> {
    let node = node(&shelf)?;
    let page = library::works(
        &state.intake.pool,
        &filters.into(),
        node.as_ref(),
        (shelf.sort, shelf.order),
        shelf.offset,
        limit(shelf.limit),
    )
    .await?;
    Ok(Json(PageView {
        total: page.total,
        entries: page.entries.into_iter().map(LibraryRow::from).collect(),
    }))
}

/// Whether the tree lists the nodes without works.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TreeQuery {
    /// Lists every node, also those under which the filters select no work; `false` when
    /// absent, which lists the nodes with works and their ancestors.
    #[serde(default)]
    include_empty: bool,
}

/// Lists the nodes of an axis with the count of the works under each that the filters and the
/// search select.
#[utoipa::path(
    get,
    operation_id = "getLibraryTree",
    path = "/api/library/tree/{axis}",
    tag = "catalogue",
    params(("axis" = Axis, Path, description = "The axis"), LibraryFilters, TreeQuery),
    responses((status = OK, body = LibraryTree))
)]
pub async fn tree(
    State(state): State<AppState>,
    Path(axis): Path<Axis>,
    Query(filters): Query<LibraryFilters>,
    Query(query): Query<TreeQuery>,
) -> Result<Json<LibraryTree>, ApiError> {
    let intake = &state.intake;
    let mut tree = library::tree(&intake.pool, &filters.into(), axis, &intake.config.forms).await?;
    if !query.include_empty {
        // A node's count includes its descendants' works, so an ancestor of a node with works
        // has works too.
        tree.nodes.retain(|node| node.count > 0);
    }
    Ok(Json(tree.into()))
}

fn node(shelf: &ShelfQuery) -> Result<Option<Node>, ApiError> {
    let invalid = || ApiError::bad_request("the node is not a node of the axis");
    let id = |text: &str| text.parse::<i64>().map_err(|_| invalid());
    match (shelf.axis, shelf.node.as_deref(), shelf.unsorted) {
        (_, None, false) => Ok(None),
        (Some(Axis::Subject), None, true) => Ok(Some(Node::Unsorted)),
        (_, _, true) | (None, Some(_), false) => Err(invalid()),
        (Some(Axis::Subject), Some(key), false) => Ok(Some(Node::Subject(key.to_owned()))),
        (Some(Axis::Author), Some(text), false) => Ok(Some(Node::Author(AgentId(id(text)?)))),
        (Some(Axis::Form), Some(key), false) => Ok(Some(Node::Form(key.to_owned()))),
        (Some(Axis::Location), Some(text), false) => {
            Ok(Some(Node::Location(LocationId(id(text)?))))
        }
    }
}

impl From<LibraryFilters> for Filters {
    fn from(query: LibraryFilters) -> Self {
        Self {
            subject: query.subject,
            form: query.form,
            contributor: query.contributor,
            language: query.language,
            year_from: query.year_from,
            year_to: query.year_to,
            holding: query.holding,
            location: query.location,
            condition: query.condition,
            on_loan: query.on_loan,
            reading: query.reading,
            form_unverified: query.form_unverified,
            query: query.q,
        }
    }
}

impl From<Row> for LibraryRow {
    fn from(row: Row) -> Self {
        Self {
            id: row.id,
            title: row.title,
            author: row.author,
            year: row.year,
            form: row.form,
            cover: row.cover,
            badges: row.badges,
        }
    }
}

impl From<Tree> for LibraryTree {
    fn from(tree: Tree) -> Self {
        Self {
            nodes: tree
                .nodes
                .into_iter()
                .map(|node| LibraryNode {
                    id: node.id,
                    label: node.label,
                    parent: node.parent,
                    count: node.count,
                })
                .collect(),
            unsorted: tree.unsorted,
        }
    }
}
