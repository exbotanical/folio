use std::collections::HashMap;

use sqlx::types::Json;
use sqlx::{Connection, Executor, FromRow, Sqlite, SqliteConnection, SqlitePool};

use super::search::ListFilter;
use super::{Error, Page, Transaction, integer, search};
use crate::core::model::agent::{Agent, AgentId};
use crate::core::model::contribution::Contribution;

const ENTITY: &str = "agent";

#[derive(FromRow)]
struct AgentRow {
    authorized_name: String,
    display_name: String,
    sort_name: String,
    lc_uri: Option<String>,
    wikidata_id: Option<String>,
    original_script_name: Option<String>,
    notes: Option<String>,
}

/// # Errors
///
/// Returns [`Error::Conflict`] when another agent has the LC URI or Wikidata ID or an alias
/// repeats, and [`Error::Database`] when a query fails.
pub async fn create(conn: &mut SqliteConnection, agent: &Agent) -> Result<AgentId, Error> {
    let mut tx = conn.begin().await?;
    let id = sqlx::query_scalar(
        "INSERT INTO agents (authorized_name, display_name, sort_name, lc_uri, wikidata_id, \
         original_script_name, notes) VALUES (?, ?, ?, ?, ?, ?, ?) RETURNING id",
    )
    .bind(&agent.authorized_name)
    .bind(&agent.display_name)
    .bind(&agent.sort_name)
    .bind(&agent.lc_uri)
    .bind(&agent.wikidata_id)
    .bind(&agent.original_script_name)
    .bind(&agent.notes)
    .fetch_one(&mut *tx)
    .await
    .map_err(Error::constraint(ENTITY))?;
    insert_aliases(&mut tx, id, &agent.aliases).await?;
    tx.commit().await?;
    Ok(id)
}

/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn get(conn: &mut SqliteConnection, id: AgentId) -> Result<Option<Agent>, Error> {
    let Some(row) = sqlx::query_as::<_, AgentRow>(
        "SELECT authorized_name, display_name, sort_name, lc_uri, wikidata_id, \
         original_script_name, notes FROM agents WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?
    else {
        return Ok(None);
    };
    let aliases =
        sqlx::query_scalar("SELECT name FROM agent_aliases WHERE agent_id = ? ORDER BY id")
            .bind(id)
            .fetch_all(&mut *conn)
            .await?;
    Ok(Some(Agent {
        authorized_name: row.authorized_name,
        display_name: row.display_name,
        sort_name: row.sort_name,
        lc_uri: row.lc_uri,
        wikidata_id: row.wikidata_id,
        original_script_name: row.original_script_name,
        notes: row.notes,
        aliases,
    }))
}

/// The stored agents that the contributions name, each once.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn named(
    conn: &mut SqliteConnection,
    contributions: &[Contribution],
) -> Result<HashMap<AgentId, Agent>, Error> {
    let mut agents = HashMap::new();
    for contribution in contributions {
        if !agents.contains_key(&contribution.agent)
            && let Some(agent) = get(conn, contribution.agent).await?
        {
            agents.insert(contribution.agent, agent);
        }
    }
    Ok(agents)
}

/// The agent with the LC URI, or else the agent with the authorized name.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn find<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    lc_uri: Option<&str>,
    authorized_name: &str,
) -> Result<Option<AgentId>, Error> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM agents WHERE lc_uri = ?1 OR authorized_name = ?2 \
         ORDER BY coalesce(lc_uri = ?1, 0) DESC, id LIMIT 1",
    )
    .bind(lc_uri)
    .bind(authorized_name)
    .fetch_optional(db)
    .await?)
}

/// Replaces the agent's values and aliases.
///
/// # Errors
///
/// Returns [`Error::NotFound`] when no agent has the id, [`Error::Conflict`] as [`create`] does,
/// and [`Error::Database`] when a query fails.
pub async fn update(conn: &mut SqliteConnection, id: AgentId, agent: &Agent) -> Result<(), Error> {
    let mut tx = conn.begin().await?;
    let updated = sqlx::query(
        "UPDATE agents SET authorized_name = ?, display_name = ?, sort_name = ?, lc_uri = ?, \
         wikidata_id = ?, original_script_name = ?, notes = ? WHERE id = ?",
    )
    .bind(&agent.authorized_name)
    .bind(&agent.display_name)
    .bind(&agent.sort_name)
    .bind(&agent.lc_uri)
    .bind(&agent.wikidata_id)
    .bind(&agent.original_script_name)
    .bind(&agent.notes)
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(Error::constraint(ENTITY))?;
    if updated.rows_affected() == 0 {
        return Err(Error::not_found(ENTITY, &id.0));
    }
    sqlx::query("DELETE FROM agent_aliases WHERE agent_id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    insert_aliases(&mut tx, id, &agent.aliases).await?;
    tx.commit().await?;
    Ok(())
}

/// Deletes an agent that no work or edition names.
///
/// # Errors
///
/// Returns [`Error::NotFound`] when no agent has the id, [`Error::BrokenReference`] when a work or
/// edition names the agent, and [`Error::Database`] when a query fails.
pub async fn delete(conn: &mut SqliteConnection, id: AgentId) -> Result<(), Error> {
    let deleted = sqlx::query("DELETE FROM agents WHERE id = ?")
        .bind(id)
        .execute(&mut *conn)
        .await
        .map_err(Error::constraint(ENTITY))?;
    if deleted.rows_affected() == 0 {
        return Err(Error::not_found(ENTITY, &id.0));
    }
    Ok(())
}

/// Records that two agents are identities of one person, such as a pseudonym and a legal name.
///
/// # Errors
///
/// Returns [`Error::BrokenReference`] when either agent does not exist, and [`Error::Database`]
/// when the agents are the same or a query fails.
pub async fn link(pool: &SqlitePool, first: AgentId, second: AgentId) -> Result<(), Error> {
    sqlx::query(
        "INSERT INTO agent_links (agent_id, linked_agent_id) VALUES (?, ?) \
         ON CONFLICT DO NOTHING",
    )
    .bind(first.min(second))
    .bind(first.max(second))
    .execute(pool)
    .await
    .map_err(Error::constraint(ENTITY))?;
    Ok(())
}

/// Removes the link between two agents, if there is one.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn unlink(pool: &SqlitePool, first: AgentId, second: AgentId) -> Result<(), Error> {
    sqlx::query("DELETE FROM agent_links WHERE agent_id = ? AND linked_agent_id = ?")
        .bind(first.min(second))
        .bind(first.max(second))
        .execute(pool)
        .await?;
    Ok(())
}

/// The agents in order of sort name, `limit` of them from `offset`. With a query, only the
/// agents who contributed to a work whose contributors' names contain every word of it as a
/// word prefix.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn list(
    pool: &SqlitePool,
    query: Option<&str>,
    offset: u32,
    limit: u32,
) -> Result<Page<(AgentId, Agent)>, Error> {
    let expression = match search::filter(query) {
        ListFilter::Every => None,
        ListFilter::Matching(expression) => Some(expression),
        ListFilter::Nothing => return Ok(Page::empty()),
    };
    let expression = expression.map(|expression| format!("names : ({expression})"));
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM agents WHERE ?1 IS NULL OR id IN (SELECT agent_id FROM work_agents \
         WHERE work_id IN (SELECT rowid FROM work_search WHERE work_search MATCH ?1))",
    )
    .bind(&expression)
    .fetch_one(pool)
    .await?;
    let ids: Vec<AgentId> = sqlx::query_scalar(
        "SELECT id FROM agents WHERE ?1 IS NULL OR id IN (SELECT agent_id FROM work_agents \
         WHERE work_id IN (SELECT rowid FROM work_search WHERE work_search MATCH ?1)) \
         ORDER BY sort_name COLLATE NOCASE, id LIMIT ?2 OFFSET ?3",
    )
    .bind(&expression)
    .bind(integer(limit))
    .bind(integer(offset))
    .fetch_all(pool)
    .await?;
    let mut conn = pool.acquire().await?;
    let mut entries = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(agent) = get(&mut conn, id).await? {
            entries.push((id, agent));
        }
    }
    Ok(Page {
        total: u32::try_from(total).unwrap_or(u32::MAX),
        entries,
    })
}

/// The agents linked to `id`, in order of id.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn linked<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    id: AgentId,
) -> Result<Vec<AgentId>, Error> {
    Ok(linked_to(db, &[id]).await?.remove(&id).unwrap_or_default())
}

/// The agents linked to each of the agents, in order of id, under each agent that has any.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn linked_to<'c>(
    db: impl Executor<'c, Database = Sqlite>,
    ids: &[AgentId],
) -> Result<HashMap<AgentId, Vec<AgentId>>, Error> {
    let pairs = sqlx::query_as::<_, (AgentId, AgentId)>(
        "SELECT agent_id, linked_agent_id FROM agent_links \
         WHERE agent_id IN (SELECT value FROM json_each(?1)) \
         UNION SELECT linked_agent_id, agent_id FROM agent_links \
         WHERE linked_agent_id IN (SELECT value FROM json_each(?1)) ORDER BY 1, 2",
    )
    .bind(Json(ids))
    .fetch_all(db)
    .await?;
    let mut linked: HashMap<AgentId, Vec<AgentId>> = HashMap::new();
    for (id, other) in pairs {
        linked.entry(id).or_default().push(other);
    }
    Ok(linked)
}

async fn insert_aliases(
    tx: &mut Transaction<'_>,
    id: AgentId,
    aliases: &[String],
) -> Result<(), Error> {
    for alias in aliases {
        sqlx::query("INSERT INTO agent_aliases (agent_id, name) VALUES (?, ?)")
            .bind(id)
            .bind(alias)
            .execute(&mut **tx)
            .await
            .map_err(Error::constraint(ENTITY))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fields::FieldDefinitions;
    use crate::core::model::contribution::Contribution;
    use crate::core::model::role::Role;
    use crate::core::model::work::{Work, WorkType};
    use crate::store::{memory, testing, works};

    fn spengler() -> Agent {
        Agent {
            authorized_name: "Spengler, Oswald, 1880-1936".into(),
            display_name: "Oswald Spengler".into(),
            sort_name: "Spengler, Oswald".into(),
            lc_uri: Some("http://id.loc.gov/authorities/names/n50021162".into()),
            wikidata_id: Some("Q57180".into()),
            original_script_name: None,
            notes: Some("German historian".into()),
            aliases: vec!["Shpengler, Osvalʹd".into(), "Шпенглер, Освальд".into()],
        }
    }

    #[tokio::test]
    async fn agents_round_trip_through_create_update_and_delete() {
        let pool = memory().await;
        let id = create(&mut pool.acquire().await.unwrap(), &spengler())
            .await
            .unwrap();
        assert_eq!(
            get(&mut pool.acquire().await.unwrap(), id).await.unwrap(),
            Some(spengler())
        );

        let revised = Agent {
            notes: None,
            aliases: vec!["Spengler, O.".into()],
            ..spengler()
        };
        update(&mut pool.acquire().await.unwrap(), id, &revised)
            .await
            .unwrap();
        assert_eq!(
            get(&mut pool.acquire().await.unwrap(), id).await.unwrap(),
            Some(revised)
        );

        delete(&mut pool.acquire().await.unwrap(), id)
            .await
            .unwrap();
        assert_eq!(
            get(&mut pool.acquire().await.unwrap(), id).await.unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn missing_and_conflicting_agents_are_errors() {
        let pool = memory().await;
        let id = create(&mut pool.acquire().await.unwrap(), &spengler())
            .await
            .unwrap();
        let missing = AgentId(id.0 + 1);
        assert!(matches!(
            create(&mut pool.acquire().await.unwrap(), &spengler()).await,
            Err(Error::Conflict { .. })
        ));
        let repeated_alias = Agent {
            lc_uri: None,
            wikidata_id: None,
            aliases: vec!["A".into(), "A".into()],
            ..spengler()
        };
        assert!(matches!(
            create(&mut pool.acquire().await.unwrap(), &repeated_alias).await,
            Err(Error::Conflict { .. })
        ));
        assert!(matches!(
            update(&mut pool.acquire().await.unwrap(), missing, &spengler()).await,
            Err(Error::NotFound { .. })
        ));
        assert!(matches!(
            delete(&mut pool.acquire().await.unwrap(), missing).await,
            Err(Error::NotFound { .. })
        ));
    }

    #[tokio::test]
    async fn links_are_symmetric() {
        let pool = memory().await;
        let twain = create(
            &mut pool.acquire().await.unwrap(),
            &testing::agent("Twain, Mark, 1835-1910"),
        )
        .await
        .unwrap();
        let clemens = create(
            &mut pool.acquire().await.unwrap(),
            &testing::agent("Clemens, Samuel Langhorne, 1835-1910"),
        )
        .await
        .unwrap();
        let other = create(
            &mut pool.acquire().await.unwrap(),
            &testing::agent("Orwell, George, 1903-1950"),
        )
        .await
        .unwrap();
        link(&pool, clemens, twain).await.unwrap();
        link(&pool, twain, clemens).await.unwrap();
        assert_eq!(
            (
                linked(&pool, twain).await.unwrap(),
                linked(&pool, clemens).await.unwrap(),
                linked(&pool, other).await.unwrap(),
            ),
            (vec![clemens], vec![twain], vec![])
        );
        assert!(matches!(
            link(&pool, twain, AgentId(99)).await,
            Err(Error::BrokenReference { .. })
        ));
        assert!(matches!(
            link(&pool, twain, twain).await,
            Err(Error::Invalid { .. })
        ));
        unlink(&pool, twain, clemens).await.unwrap();
        unlink(&pool, twain, other).await.unwrap();
        assert_eq!(linked(&pool, clemens).await.unwrap(), []);
    }

    #[tokio::test]
    async fn list_pages_by_sort_name_and_filters_by_contributors_names() {
        let pool = memory().await;
        let mut ids = Vec::new();
        for name in ["Orwell, George", "Blair, Eric", "Huxley, Aldous"] {
            ids.push(
                create(&mut pool.acquire().await.unwrap(), &testing::agent(name))
                    .await
                    .unwrap(),
            );
        }
        let work = Work {
            contributions: vec![Contribution {
                agent: ids[0],
                role: Role::Author,
            }],
            ..Work::new("Animal Farm", WorkType::Monograph)
        };
        works::create(
            &mut pool.acquire().await.unwrap(),
            &FieldDefinitions::default(),
            &work,
        )
        .await
        .unwrap();
        let names = |page: Page<(AgentId, Agent)>| {
            let names: Vec<String> = page
                .entries
                .into_iter()
                .map(|(_, agent)| agent.sort_name)
                .collect();
            (page.total, names)
        };
        let cases: [testing::ListCase; 4] = [
            (None, 0, 2, (3, &["Blair, Eric", "Huxley, Aldous"])),
            (None, 2, 2, (3, &["Orwell, George"])),
            (Some("orw"), 0, 10, (1, &["Orwell, George"])),
            (Some("* -"), 0, 10, (0, &[])),
        ];
        for (query, offset, limit, (total, expected)) in cases {
            assert_eq!(
                names(list(&pool, query, offset, limit).await.unwrap()),
                (
                    total,
                    expected.iter().map(|name| (*name).to_owned()).collect()
                ),
                "{query:?} {offset}"
            );
        }
    }
}
