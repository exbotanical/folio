use sqlx::{Connection, Executor, FromRow, Sqlite, SqliteConnection, SqlitePool};

use super::{Error, Transaction};
use crate::core::model::agent::{Agent, AgentId};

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
pub async fn update(pool: &SqlitePool, id: AgentId, agent: &Agent) -> Result<(), Error> {
    let mut tx = pool.begin().await?;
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
pub async fn delete(pool: &SqlitePool, id: AgentId) -> Result<(), Error> {
    let deleted = sqlx::query("DELETE FROM agents WHERE id = ?")
        .bind(id)
        .execute(pool)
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

/// The agents linked to `id`, in order of id.
///
/// # Errors
///
/// Returns [`Error::Database`] when a query fails.
pub async fn linked(pool: &SqlitePool, id: AgentId) -> Result<Vec<AgentId>, Error> {
    Ok(sqlx::query_scalar(
        "SELECT linked_agent_id FROM agent_links WHERE agent_id = ?1 \
         UNION SELECT agent_id FROM agent_links WHERE linked_agent_id = ?1 ORDER BY 1",
    )
    .bind(id)
    .fetch_all(pool)
    .await?)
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
    use crate::store::{memory, testing};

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
        update(&pool, id, &revised).await.unwrap();
        assert_eq!(
            get(&mut pool.acquire().await.unwrap(), id).await.unwrap(),
            Some(revised)
        );

        delete(&pool, id).await.unwrap();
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
            update(&pool, missing, &spengler()).await,
            Err(Error::NotFound { .. })
        ));
        assert!(matches!(
            delete(&pool, missing).await,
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
        assert!(link(&pool, twain, twain).await.is_err());
    }
}
