//! The library's shelf view: the works under a node of one axis that the filters and the search
//! select, one page of them in one query, and the tree of each axis with the count of works
//! under each node in one query.

use std::collections::HashMap;

use sqlx::{FromRow, SqlitePool};

use super::{Error, Page, integer, search};
use crate::core::genre::Forms;
use crate::core::model::agent::AgentId;
use crate::core::model::edition::EditionId;
use crate::core::model::library::{Axis, Badge, Holding, Order, Sort};
use crate::core::model::location::LocationId;
use crate::core::model::work::{ReadingStatus, WorkId};

/// The filters of the shelf view; each one that is set narrows the works.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filters {
    /// A subject key; the works assigned it or one of its descendants.
    pub subject: Option<String>,
    /// A form key.
    pub form: Option<String>,
    /// Words that the names of a contributor in any role, of the work or of an edition, contain
    /// as word prefixes.
    pub contributor: Option<String>,
    /// The language code of an edition.
    pub language: Option<String>,
    /// The first year of the range that an edition's year falls in.
    pub year_from: Option<i32>,
    /// The last year of that range.
    pub year_to: Option<i32>,
    pub holding: Option<Holding>,
    /// A location; the works with a copy shelved there or in a location under it.
    pub location: Option<LocationId>,
    /// The value of the `condition` field of a physical copy.
    pub condition: Option<String>,
    /// Whether a copy of the work is on loan.
    pub on_loan: Option<bool>,
    pub reading: Option<ReadingStatus>,
    /// Whether the work's form is the fallback that the rules chose without a classification
    /// behind it.
    pub form_unverified: Option<bool>,
    /// Words that the titles or names of the work contain as word prefixes.
    pub query: Option<String>,
}

/// A node of an axis, whose works the rows list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    /// The works assigned the subject or one of its descendants.
    Subject(String),
    /// The works assigned no subject.
    Unsorted,
    /// The works whose contributors include the agent as an author.
    Author(AgentId),
    Form(String),
    /// The works with a copy shelved at the location or under it.
    Location(LocationId),
}

/// The badges in the order of their bits in a row's `badges` column.
const BADGES: [Badge; 5] = [
    Badge::Pdf,
    Badge::Epub,
    Badge::Audiobook,
    Badge::Physical,
    Badge::OnLoan,
];

/// A work as the shelf view lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub id: WorkId,
    pub title: String,
    /// The display name of the first author.
    pub author: Option<String>,
    /// The earliest year of the work's editions.
    pub year: Option<i32>,
    pub form: Option<String>,
    /// The first edition with a cover URL or an audiobook, whose cover its audio files embed.
    pub cover: Option<EditionId>,
    /// The kinds of copy that the work is owned in, and whether one is on loan.
    pub badges: Vec<Badge>,
}

/// A node of an axis with the count of the works under it that the filters select.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeNode {
    /// The subject key, agent id, form key, or location id.
    pub id: String,
    pub label: String,
    pub parent: Option<String>,
    pub count: u32,
}

/// The nodes of an axis in display order, each parent before its children.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tree {
    pub nodes: Vec<TreeNode>,
    /// The count of the works without a subject, on the subject axis.
    pub unsorted: Option<u32>,
}

#[derive(FromRow)]
struct PageRow {
    id: WorkId,
    title: String,
    author: Option<String>,
    year: Option<i32>,
    form: Option<String>,
    cover: Option<EditionId>,
    /// One bit per badge, in the order of [`BADGES`].
    badges: i64,
    total: i64,
}

impl From<PageRow> for Row {
    fn from(row: PageRow) -> Self {
        Self {
            id: row.id,
            title: row.title,
            author: row.author,
            year: row.year,
            form: row.form,
            cover: row.cover,
            badges: BADGES
                .iter()
                .enumerate()
                .filter(|(bit, _)| row.badges & (1 << bit) != 0)
                .map(|(_, badge)| *badge)
                .collect(),
        }
    }
}

#[derive(FromRow)]
struct CountRow {
    id: Option<String>,
    label: Option<String>,
    parent: Option<String>,
    count: i64,
}

/// The filters as the statements bind them.
struct Bound<'a> {
    filters: &'a Filters,
    search: Option<String>,
    nothing: bool,
}

impl<'a> Bound<'a> {
    /// The filters with one FTS5 expression for the search and the contributor; a search or
    /// contributor without a word matches nothing.
    fn new(filters: &'a Filters) -> Self {
        let query = filters.query.as_deref().map(search::match_expression);
        let contributor = filters
            .contributor
            .as_deref()
            .map(|text| search::column_expression("names", text));
        let nothing = matches!(query, Some(None)) || matches!(contributor, Some(None));
        let parts: Vec<String> = [query.flatten(), contributor.flatten()]
            .into_iter()
            .flatten()
            .map(|expression| format!("({expression})"))
            .collect();
        Self {
            filters,
            search: (!parts.is_empty()).then(|| parts.join(" AND ")),
            nothing,
        }
    }
}

/// The common table expressions of every statement: `holdings`, the copies of each work;
/// `shelved`, the location filter with the locations under it; and `filtered`, the ids of the
/// works that the filters select. The filters bind `?1` to `?12`.
macro_rules! filtered {
    () => {
        "WITH RECURSIVE \
         holdings (work_id, pdf, epub, audiobook, physical, digital, on_loan, added) \
         AS MATERIALIZED ( \
             SELECT editions.work_id, \
                 coalesce(max(item_files.format = 'pdf'), 0), \
                 coalesce(max(item_files.format = 'epub'), 0), \
                 coalesce(max(item_files.format = 'audiobook'), 0), \
                 max(items.kind = 'physical'), \
                 max(items.kind = 'file'), \
                 max(loans.id IS NOT NULL), \
                 min(items.created_at) \
             FROM items \
             JOIN editions ON editions.id = items.edition_id \
             LEFT JOIN item_files ON item_files.item_id = items.id \
             LEFT JOIN loans ON loans.item_id = items.id AND loans.returned_at IS NULL \
             GROUP BY editions.work_id \
         ), \
         shelved (id) AS ( \
             SELECT id FROM locations WHERE id = ?8 \
             UNION SELECT locations.id FROM locations JOIN shelved ON locations.parent_id = shelved.id \
         ), \
         filtered (id) AS MATERIALIZED ( \
             SELECT works.id FROM works \
             LEFT JOIN holdings ON holdings.work_id = works.id \
             WHERE NOT ?12 \
             AND (?1 IS NULL OR works.id IN (SELECT work_id FROM work_subjects \
                  WHERE subject_key = ?1 OR substr(subject_key, 1, length(?1) + 1) = ?1 || '/')) \
             AND (?2 IS NULL OR works.form = ?2) \
             AND (?3 IS NULL OR works.id IN \
                  (SELECT rowid FROM work_search WHERE work_search MATCH ?3)) \
             AND (?4 IS NULL OR works.id IN (SELECT work_id FROM editions WHERE language = ?4)) \
             AND ((?5 IS NULL AND ?6 IS NULL) OR works.id IN (SELECT work_id FROM editions \
                  WHERE year BETWEEN coalesce(?5, year) AND coalesce(?6, year))) \
             AND (?7 IS NULL OR CASE ?7 \
                  WHEN 'pdf' THEN holdings.pdf \
                  WHEN 'epub' THEN holdings.epub \
                  WHEN 'audiobook' THEN holdings.audiobook \
                  WHEN 'physical' THEN holdings.physical \
                  ELSE holdings.digital AND holdings.physical END) \
             AND (?8 IS NULL OR works.id IN (SELECT editions.work_id FROM item_location \
                  JOIN items ON items.id = item_location.item_id \
                  JOIN editions ON editions.id = items.edition_id \
                  WHERE item_location.location_id IN (SELECT id FROM shelved))) \
             AND (?9 IS NULL OR works.id IN (SELECT editions.work_id FROM items \
                  JOIN editions ON editions.id = items.edition_id \
                  WHERE items.kind = 'physical' AND items.condition = ?9)) \
             AND (?10 IS NULL OR coalesce(holdings.on_loan, 0) = ?10) \
             AND (?11 IS NULL OR works.reading_status = ?11) \
             AND (?13 IS NULL OR coalesce( \
                  works.form_source = 'rule' AND works.form_evidence IS NULL, 0) = ?13) \
         ) "
    };
}

macro_rules! bind_filters {
    ($statement:expr, $bound:expr) => {{
        let filters = $bound.filters;
        $statement
            .bind(&filters.subject)
            .bind(&filters.form)
            .bind(&$bound.search)
            .bind(&filters.language)
            .bind(filters.year_from)
            .bind(filters.year_to)
            .bind(filters.holding)
            .bind(filters.location)
            .bind(&filters.condition)
            .bind(filters.on_loan)
            .bind(filters.reading)
            .bind($bound.nothing)
            .bind(filters.form_unverified)
    }};
}

const ROWS: &str = concat!(
    filtered!(),
    ", node_shelved (id) AS ( \
         SELECT id FROM locations WHERE id = ?18 \
         UNION SELECT locations.id FROM locations \
         JOIN node_shelved ON locations.parent_id = node_shelved.id \
     ), \
     selected AS ( \
         SELECT works.id, works.preferred_title AS title, works.form, \
             author.display_name AS author, author.sort_name AS author_sort, \
             (SELECT min(year) FROM editions WHERE work_id = works.id) AS year, \
             (SELECT id FROM editions WHERE work_id = works.id AND (cover_url IS NOT NULL \
              OR id IN (SELECT items.edition_id FROM items \
                  JOIN item_files ON item_files.item_id = items.id \
                  WHERE item_files.format = 'audiobook')) \
              ORDER BY id LIMIT 1) AS cover, \
             coalesce(holdings.pdf, 0) AS pdf, coalesce(holdings.epub, 0) AS epub, \
             coalesce(holdings.audiobook, 0) AS audiobook, \
             coalesce(holdings.physical, 0) AS physical, \
             coalesce(holdings.on_loan, 0) AS on_loan, holdings.added \
         FROM filtered \
         JOIN works ON works.id = filtered.id \
         LEFT JOIN holdings ON holdings.work_id = works.id \
         LEFT JOIN agents AS author ON author.id = (SELECT agent_id FROM work_contributions \
             WHERE work_id = works.id AND role = 'aut' ORDER BY position LIMIT 1) \
         WHERE (?14 IS NULL OR works.id IN (SELECT work_id FROM work_subjects \
                WHERE subject_key = ?14 OR substr(subject_key, 1, length(?14) + 1) = ?14 || '/')) \
         AND (NOT ?15 OR works.id NOT IN (SELECT work_id FROM work_subjects)) \
         AND (?16 IS NULL OR works.id IN (SELECT work_id FROM work_contributions \
              WHERE agent_id = ?16 AND role = 'aut')) \
         AND (?17 IS NULL OR works.form = ?17) \
         AND (?18 IS NULL OR works.id IN (SELECT editions.work_id FROM item_location \
              JOIN items ON items.id = item_location.item_id \
              JOIN editions ON editions.id = items.edition_id \
              WHERE item_location.location_id IN (SELECT id FROM node_shelved))) \
     ) \
     SELECT id, title, author, year, form, cover, \
         (pdf | (epub << 1) | (audiobook << 2) | (physical << 3) | (on_loan << 4)) AS badges, \
         count(*) OVER () AS total \
     FROM selected \
     ORDER BY \
         CASE ?19 WHEN 'author' THEN author_sort IS NULL WHEN 'year' THEN year IS NULL \
             WHEN 'added' THEN added IS NULL ELSE 0 END, \
         CASE WHEN ?20 = 'asc' THEN CASE ?19 WHEN 'author' THEN author_sort \
             WHEN 'year' THEN year WHEN 'added' THEN added ELSE title END END COLLATE NOCASE ASC, \
         CASE WHEN ?20 = 'desc' THEN CASE ?19 WHEN 'author' THEN author_sort \
             WHEN 'year' THEN year WHEN 'added' THEN added ELSE title END END COLLATE NOCASE DESC, \
         title COLLATE NOCASE, id \
     LIMIT ?21 OFFSET ?22"
);

const COUNT: &str = concat!(filtered!(), "SELECT count(*) FROM filtered");

const SUBJECT_TREE: &str = concat!(
    filtered!(),
    "SELECT id, label, parent, count FROM ( \
         SELECT subjects.key AS id, subjects.label AS label, subjects.parent_key AS parent, \
             (SELECT count(DISTINCT work_id) FROM work_subjects \
              WHERE (subject_key = subjects.key \
                     OR substr(subject_key, 1, length(subjects.key) + 1) = subjects.key || '/') \
              AND work_id IN (SELECT id FROM filtered)) AS count, \
             subjects.position AS position \
         FROM subjects \
         UNION ALL \
         SELECT NULL, NULL, NULL, \
             (SELECT count(*) FROM filtered WHERE id NOT IN (SELECT work_id FROM work_subjects)), \
             NULL \
     ) ORDER BY position IS NULL, position"
);

const AUTHOR_TREE: &str = concat!(
    filtered!(),
    "SELECT CAST(agents.id AS TEXT) AS id, agents.sort_name AS label, NULL AS parent, \
         count(DISTINCT work_contributions.work_id) AS count \
     FROM work_contributions \
     JOIN agents ON agents.id = work_contributions.agent_id \
     WHERE work_contributions.role = 'aut' \
     AND work_contributions.work_id IN (SELECT id FROM filtered) \
     GROUP BY agents.id \
     ORDER BY agents.sort_name COLLATE NOCASE, agents.id"
);

const FORM_TREE: &str = concat!(
    filtered!(),
    "SELECT form AS id, NULL AS label, NULL AS parent, count(*) AS count FROM works \
     WHERE form IS NOT NULL AND id IN (SELECT id FROM filtered) GROUP BY form"
);

const LOCATION_TREE: &str = concat!(
    filtered!(),
    ", ancestry (location_id, ancestor) AS ( \
         SELECT id, id FROM locations \
         UNION ALL SELECT ancestry.location_id, locations.parent_id FROM ancestry \
         JOIN locations ON locations.id = ancestry.ancestor WHERE locations.parent_id IS NOT NULL \
     ) \
     SELECT CAST(locations.id AS TEXT) AS id, locations.name AS label, \
         CAST(locations.parent_id AS TEXT) AS parent, \
         (SELECT count(DISTINCT editions.work_id) FROM ancestry \
          JOIN item_location ON item_location.location_id = ancestry.location_id \
          JOIN items ON items.id = item_location.item_id \
          JOIN editions ON editions.id = items.edition_id \
          WHERE ancestry.ancestor = locations.id \
          AND editions.work_id IN (SELECT id FROM filtered)) AS count \
     FROM locations ORDER BY locations.name COLLATE NOCASE, locations.id"
);

/// The works under `node` that the filters select, sorted, `limit` of them from `offset`.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn works(
    pool: &SqlitePool,
    filters: &Filters,
    node: Option<&Node>,
    (sort, order): (Sort, Order),
    offset: u32,
    limit: u32,
) -> Result<Page<Row>, Error> {
    let bound = Bound::new(filters);
    let (subject, unsorted, author, form, location) = match node {
        None => (None, false, None, None, None),
        Some(Node::Subject(key)) => (Some(key.as_str()), false, None, None, None),
        Some(Node::Unsorted) => (None, true, None, None, None),
        Some(Node::Author(id)) => (None, false, Some(*id), None, None),
        Some(Node::Form(key)) => (None, false, None, Some(key.as_str()), None),
        Some(Node::Location(id)) => (None, false, None, None, Some(*id)),
    };
    let rows = bind_filters!(sqlx::query_as::<_, PageRow>(ROWS), bound)
        .bind(subject)
        .bind(unsorted)
        .bind(author)
        .bind(form)
        .bind(location)
        .bind(sort)
        .bind(order)
        .bind(integer(limit))
        .bind(integer(offset))
        .fetch_all(pool)
        .await?;
    let total = match rows.first() {
        Some(first) => first.total,
        None if offset == 0 => 0,
        // A page past the end has no row that carries the count.
        None => {
            bind_filters!(sqlx::query_scalar::<_, i64>(COUNT), bound)
                .fetch_one(pool)
                .await?
        }
    };
    Ok(Page {
        total: count(total),
        entries: rows.into_iter().map(Row::from).collect(),
    })
}

/// The nodes of `axis` with the count of the works under each that the filters select. The
/// author axis lists only the authors of selected works; the form axis lists the configured
/// forms in their order.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn tree(
    pool: &SqlitePool,
    filters: &Filters,
    axis: Axis,
    forms: &Forms,
) -> Result<Tree, Error> {
    let bound = Bound::new(filters);
    let statement = match axis {
        Axis::Subject => SUBJECT_TREE,
        Axis::Author => AUTHOR_TREE,
        Axis::Form => FORM_TREE,
        Axis::Location => LOCATION_TREE,
    };
    let rows = bind_filters!(sqlx::query_as::<_, CountRow>(statement), bound)
        .fetch_all(pool)
        .await?;
    Ok(match axis {
        Axis::Form => form_tree(rows, forms),
        Axis::Subject => {
            let (unsorted, nodes): (Vec<CountRow>, Vec<CountRow>) =
                rows.into_iter().partition(|row| row.id.is_none());
            Tree {
                nodes: nodes.into_iter().filter_map(tree_node).collect(),
                unsorted: Some(unsorted.first().map_or(0, |row| count(row.count))),
            }
        }
        Axis::Author | Axis::Location => Tree {
            nodes: rows.into_iter().filter_map(tree_node).collect(),
            unsorted: None,
        },
    })
}

fn form_tree(rows: Vec<CountRow>, forms: &Forms) -> Tree {
    let counts: HashMap<String, i64> = rows
        .into_iter()
        .filter_map(|row| Some((row.id?, row.count)))
        .collect();
    Tree {
        nodes: forms
            .iter()
            .map(|rule| TreeNode {
                id: rule.key.clone(),
                label: rule.label.clone(),
                parent: None,
                count: count(counts.get(&rule.key).copied().unwrap_or(0)),
            })
            .collect(),
        unsorted: None,
    }
}

fn tree_node(row: CountRow) -> Option<TreeNode> {
    Some(TreeNode {
        id: row.id?,
        label: row.label.unwrap_or_default(),
        parent: row.parent,
        count: count(row.count),
    })
}

fn count(value: i64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::macros::date;

    use super::*;
    use crate::core::config::defaults;
    use crate::core::fields::FieldDefinitions;
    use crate::core::genre::{Genres, GenresEntry, SubjectEntry};
    use crate::core::model::agent::Agent;
    use crate::core::model::contribution::Contribution;
    use crate::core::model::edition::Edition;
    use crate::core::model::item::{AudioSummary, Item, ItemFile, ItemId, ItemKind};
    use crate::core::model::loan::Loan;
    use crate::core::model::location::Location;
    use crate::core::model::role::Role;
    use crate::core::model::subject::AssignmentSource;
    use crate::core::model::work::{Form, Reading, ReadingStatus, Work, WorkType};
    use crate::store::{agents, editions, items, memory, subjects, works};

    /// Four works: Untergang (Spengler, translated by Atkinson; ethics; a treatise; 1926; a PDF
    /// and a physical copy in fine condition on Shelf A, on loan; read), Iliad (Homer; history;
    /// German, 1990; an EPUB; reading), Edda (no author, subject, form, or year; a physical copy
    /// in good condition in the Study), and Aeneid (Virgil; philosophy; 2005; no items).
    struct Catalogue {
        pool: SqlitePool,
        untergang: WorkId,
        iliad: WorkId,
        cover: EditionId,
        homer: AgentId,
        study: LocationId,
        shelf: LocationId,
    }

    fn genres() -> Genres {
        let subject = |key: &str, label: &str| SubjectEntry {
            key: key.into(),
            label: label.into(),
            lcc: vec![],
            lcsh: vec![],
            wikidata: vec![],
        };
        Genres::from_entry(GenresEntry {
            subjects: vec![
                subject("philosophy", "Philosophy"),
                subject("philosophy/ethics", "Ethics"),
                subject("history", "History"),
            ],
        })
        .unwrap()
    }

    fn forms() -> Forms {
        Forms::from_entry(defaults::forms()).unwrap()
    }

    fn person(display: &str, sort: &str) -> Agent {
        Agent {
            authorized_name: sort.into(),
            display_name: display.into(),
            sort_name: sort.into(),
            ..Agent::default()
        }
    }

    fn author(agent: AgentId) -> Vec<Contribution> {
        vec![Contribution {
            agent,
            role: Role::Author,
        }]
    }

    fn reading(status: ReadingStatus) -> Reading {
        Reading {
            status,
            started: None,
            finished: None,
        }
    }

    async fn item(
        pool: &SqlitePool,
        edition: EditionId,
        kind: ItemKind,
        condition: &str,
    ) -> ItemId {
        let fields = if condition.is_empty() {
            serde_json::Map::new()
        } else {
            json!({ "condition": condition })
                .as_object()
                .unwrap()
                .clone()
        };
        let definitions = FieldDefinitions::from_entries(defaults::fields()).unwrap();
        let item = Item {
            edition,
            part: None,
            kind,
            fields,
            notes: None,
        };
        items::create(&mut pool.acquire().await.unwrap(), &definitions, &item)
            .await
            .unwrap()
    }

    async fn file(pool: &SqlitePool, edition: EditionId, format: &str) -> ItemId {
        let id = item(pool, edition, ItemKind::File, "").await;
        let file = ItemFile {
            path: format!("{}.{format}", id.0),
            format: format.into(),
            byte_size: 10,
            sha256: "ab".repeat(32),
            partial_md5: Some(id.0.clone()),
            audio: None,
        };
        items::set_file(pool, &id, &file).await.unwrap();
        id
    }

    async fn work(pool: &SqlitePool, work: Work, subject: Option<&str>) -> WorkId {
        let id = works::create(
            &mut pool.acquire().await.unwrap(),
            &FieldDefinitions::default(),
            &work,
        )
        .await
        .unwrap();
        if let Some(key) = subject {
            subjects::assign(pool, id, key).await.unwrap();
        }
        id
    }

    async fn edition(pool: &SqlitePool, edition: Edition) -> EditionId {
        editions::create(
            &mut pool.acquire().await.unwrap(),
            &FieldDefinitions::default(),
            &edition,
        )
        .await
        .unwrap()
    }

    async fn location(pool: &SqlitePool, parent: Option<LocationId>, name: &str) -> LocationId {
        let location = Location {
            parent,
            name: name.into(),
        };
        items::create_location(pool, &location).await.unwrap()
    }

    /// Untergang with its edition, its PDF, and its physical copy on loan on the shelf.
    async fn untergang(
        pool: &SqlitePool,
        [spengler, atkinson]: [AgentId; 2],
        shelf: LocationId,
    ) -> (WorkId, EditionId) {
        let work = Work {
            contributions: author(spengler),
            form: Some(Form {
                key: "treatise".into(),
                source: AssignmentSource::Manual,
                evidence: None,
            }),
            reading: reading(ReadingStatus::Read),
            ..Work::new("Untergang des Abendlandes", WorkType::Monograph)
        };
        let untergang = self::work(pool, work, Some("philosophy/ethics")).await;
        let translated = Edition {
            language: Some("eng".into()),
            year: Some(1926),
            cover_url: Some("https://covers.test/b/id/1-L.jpg".into()),
            contributions: vec![Contribution {
                agent: atkinson,
                role: Role::Translator,
            }],
            ..Edition::new(untergang, "The Decline of the West")
        };
        let cover = edition(pool, translated).await;
        file(pool, cover, "pdf").await;
        let lent = item(pool, cover, ItemKind::Physical, "fine").await;
        items::set_location(pool, &lent, Some(shelf)).await.unwrap();
        let loan = Loan {
            item: lent,
            borrower: "A. Reader".into(),
            loaned_at: date!(2026 - 12 - 01),
            due_at: None,
            returned_at: None,
        };
        items::lend(pool, &loan).await.unwrap();
        (untergang, cover)
    }

    async fn iliad(pool: &SqlitePool, homer: AgentId) -> WorkId {
        let work = Work {
            contributions: author(homer),
            reading: reading(ReadingStatus::Reading),
            form: Some(Form {
                key: "nonfiction".into(),
                source: AssignmentSource::Rule,
                evidence: None,
            }),
            ..Work::new("Iliad", WorkType::Monograph)
        };
        let iliad = self::work(pool, work, Some("history")).await;
        let german = Edition {
            language: Some("ger".into()),
            year: Some(1990),
            ..Edition::new(iliad, "Ilias")
        };
        let german = edition(pool, german).await;
        file(pool, german, "epub").await;
        iliad
    }

    /// Edda with a physical copy in the study, and Aeneid with an edition and no items.
    async fn edda_and_aeneid(pool: &SqlitePool, study: LocationId, virgil: AgentId) {
        let edda = work(pool, Work::new("Edda", WorkType::Monograph), None).await;
        let poetic = edition(pool, Edition::new(edda, "The Poetic Edda")).await;
        let copy = item(pool, poetic, ItemKind::Physical, "good").await;
        items::set_location(pool, &copy, Some(study)).await.unwrap();
        let aeneid = Work {
            contributions: author(virgil),
            ..Work::new("Aeneid", WorkType::Monograph)
        };
        let aeneid = work(pool, aeneid, Some("philosophy")).await;
        let english = Edition {
            language: Some("eng".into()),
            year: Some(2005),
            ..Edition::new(aeneid, "The Aeneid")
        };
        edition(pool, english).await;
    }

    async fn catalogue() -> Catalogue {
        let pool = memory().await;
        subjects::sync(&pool, &genres()).await.unwrap();
        let mut conn = pool.acquire().await.unwrap();
        let mut people = Vec::new();
        for (display, sort) in [
            ("Oswald Spengler", "Spengler, Oswald"),
            ("C. F. Atkinson", "Atkinson, C. F."),
            ("Homer", "Homer"),
            ("Virgil", "Virgil"),
        ] {
            people.push(
                agents::create(&mut conn, &person(display, sort))
                    .await
                    .unwrap(),
            );
        }
        drop(conn);
        let study = location(&pool, None, "Study").await;
        let shelf = location(&pool, Some(study), "Shelf A").await;
        let (untergang, cover) = self::untergang(&pool, [people[0], people[1]], shelf).await;
        let iliad = self::iliad(&pool, people[2]).await;
        edda_and_aeneid(&pool, study, people[3]).await;
        // The items were stored in the order Untergang, Iliad, Edda, at distinct times.
        sqlx::query(
            "UPDATE items SET created_at = CASE (SELECT work_id FROM editions \
             WHERE editions.id = items.edition_id) \
             WHEN ?1 THEN '2026-01-01T00:00:00Z' WHEN ?2 THEN '2026-02-01T00:00:00Z' \
             ELSE '2026-03-01T00:00:00Z' END",
        )
        .bind(untergang)
        .bind(iliad)
        .execute(&pool)
        .await
        .unwrap();
        Catalogue {
            pool,
            untergang,
            iliad,
            cover,
            homer: people[2],
            study,
            shelf,
        }
    }

    async fn titles(
        catalogue: &Catalogue,
        filters: &Filters,
        node: Option<&Node>,
        sort: (Sort, Order),
    ) -> Vec<String> {
        works(&catalogue.pool, filters, node, sort, 0, 50)
            .await
            .unwrap()
            .entries
            .into_iter()
            .map(|row| row.title)
            .collect()
    }

    /// The filters with one change.
    fn filters(change: impl FnOnce(&mut Filters)) -> Filters {
        let mut filters = Filters::default();
        change(&mut filters);
        filters
    }

    async fn check_filters(catalogue: &Catalogue, cases: Vec<(Filters, &[&str])>) {
        for (filters, expected) in cases {
            assert_eq!(
                titles(catalogue, &filters, None, (Sort::Title, Order::Asc)).await,
                expected,
                "{filters:?}"
            );
        }
    }

    const UNTERGANG: &str = "Untergang des Abendlandes";

    #[tokio::test]
    async fn bibliographic_filters_select_works() {
        let catalogue = catalogue().await;
        let cases: Vec<(Filters, &[&str])> = vec![
            (Filters::default(), &["Aeneid", "Edda", "Iliad", UNTERGANG]),
            (
                filters(|f| f.subject = Some("philosophy".into())),
                &["Aeneid", UNTERGANG],
            ),
            (
                filters(|f| f.subject = Some("philosophy/ethics".into())),
                &[UNTERGANG],
            ),
            (filters(|f| f.form = Some("treatise".into())), &[UNTERGANG]),
            (filters(|f| f.form_unverified = Some(true)), &["Iliad"]),
            (
                filters(|f| f.form_unverified = Some(false)),
                &["Aeneid", "Edda", UNTERGANG],
            ),
            (
                filters(|f| f.contributor = Some("atkin".into())),
                &[UNTERGANG],
            ),
            (
                filters(|f| f.contributor = Some("homer".into())),
                &["Iliad"],
            ),
            (filters(|f| f.contributor = Some("iliad".into())), &[]),
            (filters(|f| f.contributor = Some(" - ".into())), &[]),
            (filters(|f| f.language = Some("ger".into())), &["Iliad"]),
            (
                filters(|f| (f.year_from, f.year_to) = (Some(1920), Some(1995))),
                &["Iliad", UNTERGANG],
            ),
            (filters(|f| f.year_from = Some(2000)), &["Aeneid"]),
            (filters(|f| f.year_to = Some(1926)), &[UNTERGANG]),
        ];
        check_filters(&catalogue, cases).await;
    }

    #[tokio::test]
    async fn copy_filters_select_works() {
        let catalogue = catalogue().await;
        let cases: Vec<(Filters, &[&str])> = vec![
            (filters(|f| f.holding = Some(Holding::Pdf)), &[UNTERGANG]),
            (filters(|f| f.holding = Some(Holding::Epub)), &["Iliad"]),
            (
                filters(|f| f.holding = Some(Holding::Physical)),
                &["Edda", UNTERGANG],
            ),
            (
                filters(|f| f.holding = Some(Holding::DigitalAndPhysical)),
                &[UNTERGANG],
            ),
            (
                filters(|f| f.location = Some(catalogue.study)),
                &["Edda", UNTERGANG],
            ),
            (
                filters(|f| f.location = Some(catalogue.shelf)),
                &[UNTERGANG],
            ),
            (filters(|f| f.condition = Some("good".into())), &["Edda"]),
            (filters(|f| f.on_loan = Some(true)), &[UNTERGANG]),
            (
                filters(|f| f.on_loan = Some(false)),
                &["Aeneid", "Edda", "Iliad"],
            ),
        ];
        check_filters(&catalogue, cases).await;
    }

    #[tokio::test]
    async fn reading_search_and_combined_filters_select_works() {
        let catalogue = catalogue().await;
        let cases: Vec<(Filters, &[&str])> = vec![
            (
                filters(|f| f.reading = Some(ReadingStatus::Read)),
                &[UNTERGANG],
            ),
            (
                filters(|f| f.reading = Some(ReadingStatus::Reading)),
                &["Iliad"],
            ),
            (
                filters(|f| f.reading = Some(ReadingStatus::NotRead)),
                &["Aeneid", "Edda"],
            ),
            (filters(|f| f.query = Some("poetic".into())), &["Edda"]),
            (
                filters(|f| f.query = Some("spengler decline".into())),
                &[UNTERGANG],
            ),
            (filters(|f| f.query = Some("\"*".into())), &[]),
            (
                filters(|f| {
                    f.subject = Some("philosophy".into());
                    f.holding = Some(Holding::Physical);
                    f.query = Some("west".into());
                }),
                &[UNTERGANG],
            ),
            (
                filters(|f| {
                    f.contributor = Some("spengler".into());
                    f.query = Some("iliad".into());
                }),
                &[],
            ),
        ];
        check_filters(&catalogue, cases).await;
    }

    #[tokio::test]
    async fn rows_sort_by_each_column_in_both_orders_with_missing_values_last() {
        let catalogue = catalogue().await;
        let cases: [((Sort, Order), [&str; 4]); 8] = [
            (
                (Sort::Title, Order::Asc),
                ["Aeneid", "Edda", "Iliad", "Untergang des Abendlandes"],
            ),
            (
                (Sort::Title, Order::Desc),
                ["Untergang des Abendlandes", "Iliad", "Edda", "Aeneid"],
            ),
            (
                (Sort::Author, Order::Asc),
                ["Iliad", "Untergang des Abendlandes", "Aeneid", "Edda"],
            ),
            (
                (Sort::Author, Order::Desc),
                ["Aeneid", "Untergang des Abendlandes", "Iliad", "Edda"],
            ),
            (
                (Sort::Year, Order::Asc),
                ["Untergang des Abendlandes", "Iliad", "Aeneid", "Edda"],
            ),
            (
                (Sort::Year, Order::Desc),
                ["Aeneid", "Iliad", "Untergang des Abendlandes", "Edda"],
            ),
            (
                (Sort::Added, Order::Asc),
                ["Untergang des Abendlandes", "Iliad", "Edda", "Aeneid"],
            ),
            (
                (Sort::Added, Order::Desc),
                ["Edda", "Iliad", "Untergang des Abendlandes", "Aeneid"],
            ),
        ];
        for (sort, expected) in cases {
            assert_eq!(
                titles(&catalogue, &Filters::default(), None, sort).await,
                expected,
                "{sort:?}"
            );
        }
    }

    #[tokio::test]
    async fn a_node_narrows_the_filtered_works() {
        let catalogue = catalogue().await;
        let every = Filters::default();
        let read = Filters {
            reading: Some(ReadingStatus::Read),
            ..Filters::default()
        };
        let cases: Vec<(Node, &Filters, &[&str])> = vec![
            (
                Node::Subject("philosophy".into()),
                &every,
                &["Aeneid", "Untergang des Abendlandes"],
            ),
            (
                Node::Subject("philosophy".into()),
                &read,
                &["Untergang des Abendlandes"],
            ),
            (Node::Unsorted, &every, &["Edda"]),
            (Node::Unsorted, &read, &[]),
            (Node::Author(catalogue.homer), &every, &["Iliad"]),
            (
                Node::Form("treatise".into()),
                &every,
                &["Untergang des Abendlandes"],
            ),
            (
                Node::Location(catalogue.study),
                &every,
                &["Edda", "Untergang des Abendlandes"],
            ),
            (
                Node::Location(catalogue.shelf),
                &read,
                &["Untergang des Abendlandes"],
            ),
        ];
        for (node, filters, expected) in cases {
            assert_eq!(
                titles(&catalogue, filters, Some(&node), (Sort::Title, Order::Asc)).await,
                expected,
                "{node:?}"
            );
        }
    }

    #[tokio::test]
    async fn an_audiobook_has_its_badge_filter_and_cover() {
        let pool = memory().await;
        let work = self::work(&pool, Work::new("Odyssey", WorkType::Audio), None).await;
        let edition = self::edition(&pool, Edition::new(work, "The Odyssey")).await;
        let id = item(&pool, edition, ItemKind::File, "").await;
        let file = ItemFile {
            path: "Homer - The Odyssey (2018)".into(),
            format: "audiobook".into(),
            byte_size: 10,
            sha256: "ab".repeat(32),
            partial_md5: None,
            audio: Some(AudioSummary {
                tracks: 12,
                duration_seconds: 3600,
            }),
        };
        items::set_file(&pool, &id, &file).await.unwrap();
        let rows = |holding| {
            let filters = filters(|f| f.holding = holding);
            let pool = pool.clone();
            async move {
                works(&pool, &filters, None, (Sort::Title, Order::Asc), 0, 10)
                    .await
                    .unwrap()
                    .entries
                    .into_iter()
                    .map(|row| (row.title, row.cover, row.badges))
                    .collect::<Vec<_>>()
            }
        };
        let odyssey = ("Odyssey".to_owned(), Some(edition), vec![Badge::Audiobook]);
        assert_eq!(
            (
                rows(None).await,
                rows(Some(Holding::Audiobook)).await,
                rows(Some(Holding::Pdf)).await
            ),
            (vec![odyssey.clone()], vec![odyssey], vec![])
        );
    }

    #[tokio::test]
    async fn a_page_carries_the_row_values_and_the_total() {
        let catalogue = catalogue().await;
        let pool = &catalogue.pool;
        let sort = (Sort::Title, Order::Asc);
        let first = works(pool, &Filters::default(), None, sort, 3, 1)
            .await
            .unwrap();
        let past = works(pool, &Filters::default(), None, sort, 10, 5)
            .await
            .unwrap();
        let iliad = works(pool, &Filters::default(), None, sort, 2, 1)
            .await
            .unwrap();
        assert_eq!(
            (first, past.total, past.entries, iliad.entries[0].clone()),
            (
                Page {
                    total: 4,
                    entries: vec![Row {
                        id: catalogue.untergang,
                        title: "Untergang des Abendlandes".into(),
                        author: Some("Oswald Spengler".into()),
                        year: Some(1926),
                        form: Some("treatise".into()),
                        cover: Some(catalogue.cover),
                        badges: vec![Badge::Pdf, Badge::Physical, Badge::OnLoan],
                    }],
                },
                4,
                vec![],
                Row {
                    id: catalogue.iliad,
                    title: "Iliad".into(),
                    author: Some("Homer".into()),
                    year: Some(1990),
                    form: Some("nonfiction".into()),
                    cover: None,
                    badges: vec![Badge::Epub],
                },
            )
        );
    }

    /// The label, parent, and count of each node.
    type Counts = Vec<(String, Option<String>, u32)>;

    fn counts(tree: &Tree) -> (Counts, Option<u32>) {
        let nodes = tree
            .nodes
            .iter()
            .map(|node| (node.label.clone(), node.parent.clone(), node.count))
            .collect();
        (nodes, tree.unsorted)
    }

    fn node(label: &str, parent: Option<&str>, count: u32) -> (String, Option<String>, u32) {
        (label.to_owned(), parent.map(str::to_owned), count)
    }

    #[tokio::test]
    async fn trees_count_the_filtered_works_under_each_node() {
        let catalogue = catalogue().await;
        let study = catalogue.study.0.to_string();
        let physical = Filters {
            holding: Some(Holding::Physical),
            ..Filters::default()
        };
        let english = Filters {
            language: Some("eng".into()),
            ..Filters::default()
        };
        let fine = Filters {
            condition: Some("fine".into()),
            ..Filters::default()
        };
        let cases = [
            (
                Axis::Subject,
                Filters::default(),
                (
                    vec![
                        node("Philosophy", None, 2),
                        node("Ethics", Some("philosophy"), 1),
                        node("History", None, 1),
                    ],
                    Some(1),
                ),
            ),
            (
                Axis::Subject,
                physical.clone(),
                (
                    vec![
                        node("Philosophy", None, 1),
                        node("Ethics", Some("philosophy"), 1),
                        node("History", None, 0),
                    ],
                    Some(1),
                ),
            ),
            (
                Axis::Author,
                Filters::default(),
                (
                    vec![
                        node("Homer", None, 1),
                        node("Spengler, Oswald", None, 1),
                        node("Virgil", None, 1),
                    ],
                    None,
                ),
            ),
            (
                Axis::Author,
                english,
                (
                    vec![node("Spengler, Oswald", None, 1), node("Virgil", None, 1)],
                    None,
                ),
            ),
            (
                Axis::Location,
                Filters::default(),
                (
                    vec![node("Shelf A", Some(&study), 1), node("Study", None, 2)],
                    None,
                ),
            ),
            (
                Axis::Location,
                fine,
                (
                    vec![node("Shelf A", Some(&study), 1), node("Study", None, 1)],
                    None,
                ),
            ),
        ];
        for (axis, filters, expected) in cases {
            let tree = tree(&catalogue.pool, &filters, axis, &forms())
                .await
                .unwrap();
            assert_eq!(counts(&tree), expected, "{axis:?} {filters:?}");
        }
    }

    #[tokio::test]
    async fn the_form_tree_lists_the_vocabulary_in_order() {
        let catalogue = catalogue().await;
        let forms = forms();
        let tree = tree(&catalogue.pool, &Filters::default(), Axis::Form, &forms)
            .await
            .unwrap();
        let expected: Vec<(String, u32)> = forms
            .iter()
            .map(|rule| {
                let used = rule.key == "treatise" || rule.key == "nonfiction";
                (rule.key.clone(), u32::from(used))
            })
            .collect();
        let found: Vec<(String, u32)> = tree
            .nodes
            .into_iter()
            .map(|node| (node.id, node.count))
            .collect();
        assert_eq!(found, expected);
    }
}
