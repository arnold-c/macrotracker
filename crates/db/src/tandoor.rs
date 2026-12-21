//! Per-user Tandoor connections (ADR 0012). Tokens arrive already sealed;
//! this module never sees a plaintext credential.
use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ToSql, ToSqlOutput, ValueRef};
use rusqlite::{Connection, OptionalExtension, Result, params};
use serde::Serialize;

/// Whether Tandoor's current version still matches the accepted one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkState {
    Current,
    Changed,
    Removed,
}

impl LinkState {
    fn as_str(self) -> &'static str {
        match self {
            Self::Current => "current",
            Self::Changed => "changed",
            Self::Removed => "removed",
        }
    }
}

impl ToSql for LinkState {
    fn to_sql(&self) -> Result<ToSqlOutput<'_>> {
        Ok(ToSqlOutput::from(self.as_str()))
    }
}

impl FromSql for LinkState {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        match value.as_str()? {
            "current" => Ok(Self::Current),
            "changed" => Ok(Self::Changed),
            "removed" => Ok(Self::Removed),
            _ => Err(FromSqlError::InvalidType),
        }
    }
}

/// A live Library recipe linked to a Tandoor recipe.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Link {
    pub food_id: String,
    pub name: String,
    pub tandoor_id: i64,
    #[serde(skip)]
    pub fingerprint: String,
    pub state: LinkState,
    pub checked_at: Option<String>,
    /// A pulled Tandoor version awaiting review.
    pub pending_update: Option<String>,
}

/// A pulled Tandoor version; `proposal` is the stored review JSON.
#[derive(Debug, Clone, PartialEq)]
pub struct PendingUpdate {
    pub id: String,
    pub food_id: String,
    pub fingerprint: String,
    pub proposal: String,
    pub revise_history: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TandoorConnection {
    pub base_url: String,
    pub sealed_token: String,
    pub watch: bool,
    pub checked_at: Option<String>,
    pub check_error: String,
}

pub fn connection(conn: &Connection, user_id: &str) -> Result<Option<TandoorConnection>> {
    conn.query_row(
        "SELECT base_url,sealed_token,watch,checked_at,check_error
         FROM tandoor_connections WHERE user_id=?1",
        [user_id],
        |row| {
            Ok(TandoorConnection {
                base_url: row.get(0)?,
                sealed_token: row.get(1)?,
                watch: row.get(2)?,
                checked_at: row.get(3)?,
                check_error: row.get(4)?,
            })
        },
    )
    .optional()
}

/// Replacing a connection clears the previous check result.
pub fn save_connection(
    conn: &Connection,
    user_id: &str,
    base_url: &str,
    sealed_token: &str,
    watch: bool,
) -> Result<()> {
    conn.execute(
        "INSERT INTO tandoor_connections(user_id,base_url,sealed_token,watch)
         VALUES (?1,?2,?3,?4)
         ON CONFLICT(user_id) DO UPDATE SET base_url=excluded.base_url,
           sealed_token=excluded.sealed_token, watch=excluded.watch,
           checked_at=NULL, check_error='',
           updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')",
        params![user_id, base_url, sealed_token, watch],
    )?;
    Ok(())
}

pub fn set_watch(conn: &Connection, user_id: &str, watch: bool) -> Result<bool> {
    Ok(conn.execute(
        "UPDATE tandoor_connections SET watch=?2 WHERE user_id=?1",
        params![user_id, watch],
    )? > 0)
}

/// Record the end of a change check; an empty error means it succeeded.
pub fn finish_check(conn: &Connection, user_id: &str, error: &str) -> Result<()> {
    conn.execute(
        "UPDATE tandoor_connections SET checked_at=strftime('%Y-%m-%dT%H:%M:%fZ','now'),
           check_error=?2 WHERE user_id=?1",
        params![user_id, error],
    )?;
    Ok(())
}

/// Enabled users watching Tandoor whose last check is a day old or missing.
pub fn due_watchers(conn: &Connection) -> Result<Vec<String>> {
    conn.prepare(
        "SELECT t.user_id FROM tandoor_connections t
         JOIN auth_accounts a ON a.user_id=t.user_id AND a.disabled=0
         WHERE t.watch=1 AND (t.checked_at IS NULL
           OR t.checked_at < strftime('%Y-%m-%dT%H:%M:%fZ','now','-1 day'))
         ORDER BY t.user_id",
    )?
    .query_map([], |row| row.get(0))?
    .collect()
}

pub fn links(conn: &Connection, user_id: &str) -> Result<Vec<Link>> {
    conn.prepare(
        "SELECT l.food_id,f.name,l.tandoor_id,l.fingerprint,l.state,l.checked_at,u.id
         FROM tandoor_links l JOIN foods f ON f.id=l.food_id
         LEFT JOIN tandoor_updates u ON u.food_id=l.food_id
         WHERE l.user_id=?1 AND f.deleted_at IS NULL ORDER BY f.name COLLATE NOCASE",
    )?
    .query_map([user_id], |row| {
        Ok(Link {
            food_id: row.get(0)?,
            name: row.get(1)?,
            tandoor_id: row.get(2)?,
            fingerprint: row.get(3)?,
            state: row.get(4)?,
            checked_at: row.get(5)?,
            pending_update: row.get(6)?,
        })
    })?
    .collect()
}

/// Store a pulled version for review, replacing an older pending one.
/// Returns its ID, or None when the recipe is not the user's linked recipe.
pub fn save_update(
    conn: &Connection,
    user_id: &str,
    food_id: &str,
    fingerprint: &str,
    proposal: &str,
    revise_history: bool,
) -> Result<Option<String>> {
    let id = uuid::Uuid::now_v7().to_string();
    let saved = conn.execute(
        "INSERT INTO tandoor_updates(id,food_id,user_id,fingerprint,proposal,revise_history)
         SELECT ?1,?2,?3,?4,?5,?6 WHERE EXISTS(
           SELECT 1 FROM tandoor_links WHERE food_id=?2 AND user_id=?3)
         ON CONFLICT(food_id) DO UPDATE SET id=excluded.id,
           fingerprint=excluded.fingerprint, proposal=excluded.proposal,
           revise_history=excluded.revise_history, created_at=excluded.created_at",
        params![id, food_id, user_id, fingerprint, proposal, revise_history],
    )?;
    Ok((saved > 0).then_some(id))
}

pub fn pending_update(conn: &Connection, user_id: &str, id: &str) -> Result<Option<PendingUpdate>> {
    conn.query_row(
        "SELECT id,food_id,fingerprint,proposal,revise_history FROM tandoor_updates
         WHERE id=?1 AND user_id=?2",
        params![id, user_id],
        |row| {
            Ok(PendingUpdate {
                id: row.get(0)?,
                food_id: row.get(1)?,
                fingerprint: row.get(2)?,
                proposal: row.get(3)?,
                revise_history: row.get(4)?,
            })
        },
    )
    .optional()
}

/// Accept the pulled version as the recipe's baseline and close the update.
/// Used after approving it in the editor, and to dismiss it unchanged.
pub fn accept_update(
    conn: &mut Connection,
    user_id: &str,
    id: &str,
    food_id: &str,
) -> Result<bool> {
    let tx = conn.transaction()?;
    let accepted = tx.execute(
        "UPDATE tandoor_links SET state='current', fingerprint=(
           SELECT fingerprint FROM tandoor_updates WHERE id=?1 AND user_id=?2 AND food_id=?3)
         WHERE food_id=?3 AND user_id=?2 AND EXISTS(
           SELECT 1 FROM tandoor_updates WHERE id=?1 AND user_id=?2 AND food_id=?3)",
        params![id, user_id, food_id],
    )? > 0;
    tx.execute(
        "DELETE FROM tandoor_updates WHERE id=?1 AND user_id=?2 AND food_id=?3",
        params![id, user_id, food_id],
    )?;
    tx.commit()?;
    Ok(accepted)
}

pub fn record_state(
    conn: &Connection,
    user_id: &str,
    food_id: &str,
    state: LinkState,
) -> Result<()> {
    conn.execute(
        "UPDATE tandoor_links SET state=?3, checked_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')
         WHERE user_id=?1 AND food_id=?2",
        params![user_id, food_id, state],
    )?;
    Ok(())
}

/// Administrator-allowed private host names, already normalized.
pub fn private_hosts(conn: &Connection) -> Result<Vec<String>> {
    conn.prepare("SELECT host FROM tandoor_private_hosts ORDER BY host")?
        .query_map([], |row| row.get(0))?
        .collect()
}

pub fn replace_private_hosts(conn: &mut Connection, hosts: &[String]) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM tandoor_private_hosts", [])?;
    for host in hosts {
        tx.execute(
            "INSERT OR IGNORE INTO tandoor_private_hosts(host) VALUES (?1)",
            [host],
        )?;
    }
    tx.commit()
}

pub fn remove_connection(conn: &Connection, user_id: &str) -> Result<bool> {
    Ok(conn.execute(
        "DELETE FROM tandoor_connections WHERE user_id=?1",
        [user_id],
    )? > 0)
}

/// The live Library recipe (ID, name) already imported from a Tandoor recipe.
pub fn linked_recipe(
    conn: &Connection,
    user_id: &str,
    tandoor_id: i64,
) -> Result<Option<(String, String)>> {
    conn.query_row(
        "SELECT f.id,f.name FROM tandoor_links l JOIN foods f ON f.id=l.food_id
         WHERE l.user_id=?1 AND l.tandoor_id=?2 AND f.deleted_at IS NULL",
        params![user_id, tandoor_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .optional()
}

/// Link the owner's live recipe to a Tandoor recipe. Links of deleted recipes
/// are replaced; a live link to another recipe is a constraint violation.
pub fn link(
    conn: &Connection,
    user_id: &str,
    food_id: &str,
    tandoor_id: i64,
    fingerprint: &str,
) -> Result<bool> {
    conn.execute(
        "DELETE FROM tandoor_links WHERE user_id=?1 AND tandoor_id=?2
           AND food_id IN (SELECT id FROM foods WHERE deleted_at IS NOT NULL)",
        params![user_id, tandoor_id],
    )?;
    let linked = conn.execute(
        "INSERT INTO tandoor_links(food_id,user_id,tandoor_id,fingerprint)
         SELECT ?1,?2,?3,?4 WHERE EXISTS(SELECT 1 FROM foods WHERE id=?1 AND user_id=?2
           AND source='recipe' AND deleted_at IS NULL)",
        params![food_id, user_id, tandoor_id, fingerprint],
    )? > 0;
    if linked {
        conn.execute(
            "DELETE FROM tandoor_imports WHERE user_id=?1 AND tandoor_id=?2",
            params![user_id, tandoor_id],
        )?;
    }
    Ok(linked)
}

/// A Tandoor recipe waiting for review after a bulk import.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct QueuedImport {
    pub tandoor_id: i64,
    pub name: String,
}

/// Queue every listed Tandoor recipe that is not already a live Library
/// recipe, keeping earlier skip choices. When the listing is complete,
/// unskipped entries that Tandoor no longer has are dropped.
pub fn queue_imports(
    conn: &mut Connection,
    user_id: &str,
    found: &[(i64, String)],
    complete: bool,
) -> Result<()> {
    let tx = conn.transaction()?;
    for (tandoor_id, name) in found {
        tx.execute(
            "INSERT INTO tandoor_imports(user_id,tandoor_id,name)
             SELECT ?1,?2,?3 WHERE NOT EXISTS(
               SELECT 1 FROM tandoor_links l JOIN foods f ON f.id=l.food_id
               WHERE l.user_id=?1 AND l.tandoor_id=?2 AND f.deleted_at IS NULL)
             ON CONFLICT(user_id,tandoor_id) DO UPDATE SET name=excluded.name",
            params![user_id, tandoor_id, name],
        )?;
    }
    if complete {
        let ids = serde_json::to_string(&found.iter().map(|(id, _)| id).collect::<Vec<_>>())
            .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
        tx.execute(
            "DELETE FROM tandoor_imports WHERE user_id=?1 AND skipped=0
               AND tandoor_id NOT IN (SELECT value FROM json_each(?2))",
            params![user_id, ids],
        )?;
    }
    tx.commit()
}

/// Queued recipes to review, excluding skipped ones.
pub fn queued_imports(conn: &Connection, user_id: &str) -> Result<Vec<QueuedImport>> {
    conn.prepare(
        "SELECT tandoor_id,name FROM tandoor_imports WHERE user_id=?1 AND skipped=0
         ORDER BY name COLLATE NOCASE, tandoor_id",
    )?
    .query_map([user_id], |row| {
        Ok(QueuedImport {
            tandoor_id: row.get(0)?,
            name: row.get(1)?,
        })
    })?
    .collect()
}

pub fn skipped_imports(conn: &Connection, user_id: &str) -> Result<i64> {
    conn.query_row(
        "SELECT count(*) FROM tandoor_imports WHERE user_id=?1 AND skipped=1",
        [user_id],
        |row| row.get(0),
    )
}

pub fn skip_import(conn: &Connection, user_id: &str, tandoor_id: i64) -> Result<bool> {
    Ok(conn.execute(
        "UPDATE tandoor_imports SET skipped=1 WHERE user_id=?1 AND tandoor_id=?2",
        params![user_id, tandoor_id],
    )? > 0)
}

pub fn requeue_skipped(conn: &Connection, user_id: &str) -> Result<usize> {
    conn.execute(
        "UPDATE tandoor_imports SET skipped=0 WHERE user_id=?1 AND skipped=1",
        [user_id],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bulk_queue_skips_linked_recipes_keeps_skips_and_clears_on_linking() {
        let mut conn = crate::test_support::memory(&["a"]);
        save_connection(&conn, "a", "https://r.example/", "sealed", false).unwrap();
        recipe(&conn, "soup", "a");
        link(&conn, "a", "soup", 1, "f").unwrap();
        let found = |ids: &[i64]| -> Vec<(i64, String)> {
            ids.iter().map(|id| (*id, format!("Recipe {id}"))).collect()
        };
        queue_imports(&mut conn, "a", &found(&[1, 2, 3, 4]), true).unwrap();
        let ids = |conn: &Connection| -> Vec<i64> {
            queued_imports(conn, "a")
                .unwrap()
                .iter()
                .map(|q| q.tandoor_id)
                .collect()
        };
        assert_eq!(ids(&conn), [2, 3, 4]);
        assert!(skip_import(&conn, "a", 3).unwrap());
        queue_imports(&mut conn, "a", &found(&[2, 3]), true).unwrap();
        assert_eq!(ids(&conn), [2]);
        assert_eq!(skipped_imports(&conn, "a").unwrap(), 1);
        queue_imports(&mut conn, "a", &found(&[5]), false).unwrap();
        assert_eq!(ids(&conn), [2, 5]);
        recipe(&conn, "stew", "a");
        link(&conn, "a", "stew", 2, "f").unwrap();
        assert_eq!(ids(&conn), [5]);
        assert_eq!(requeue_skipped(&conn, "a").unwrap(), 1);
        assert_eq!(ids(&conn), [3, 5]);
        remove_connection(&conn, "a").unwrap();
        assert!(queued_imports(&conn, "a").unwrap().is_empty());
    }

    #[test]
    fn private_hosts_are_replaced_as_a_set() {
        let mut conn = crate::test_support::memory(&[]);
        replace_private_hosts(&mut conn, &["b.lan".into(), "a.lan".into(), "a.lan".into()])
            .unwrap();
        assert_eq!(private_hosts(&conn).unwrap(), ["a.lan", "b.lan"]);
        replace_private_hosts(&mut conn, &[]).unwrap();
        assert!(private_hosts(&conn).unwrap().is_empty());
    }

    #[test]
    fn connections_are_per_user_and_replacing_clears_check_state() {
        let conn = crate::test_support::memory(&["a", "b"]);
        save_connection(&conn, "a", "https://recipes.example/", "sealed", false).unwrap();
        conn.execute(
            "UPDATE tandoor_connections SET checked_at='2026-01-01', check_error='offline'",
            [],
        )
        .unwrap();
        save_connection(&conn, "a", "https://other.example/", "sealed2", true).unwrap();
        let saved = connection(&conn, "a").unwrap().unwrap();
        assert_eq!(saved.base_url, "https://other.example/");
        assert_eq!(saved.sealed_token, "sealed2");
        assert!(saved.watch);
        assert_eq!(saved.checked_at, None);
        assert_eq!(saved.check_error, "");
        assert!(connection(&conn, "b").unwrap().is_none());
        assert!(remove_connection(&conn, "a").unwrap());
        assert!(!remove_connection(&conn, "a").unwrap());
    }

    fn recipe(conn: &Connection, id: &str, user: &str) {
        conn.execute(
            "INSERT INTO foods(id,source,name,user_id) VALUES (?1,'recipe',?1,?2)",
            [id, user],
        )
        .unwrap();
    }

    #[test]
    fn links_are_owned_unique_per_live_recipe_and_replace_deleted_ones() {
        let conn = crate::test_support::memory(&["a", "b"]);
        recipe(&conn, "soup", "a");
        recipe(&conn, "stew", "a");
        recipe(&conn, "other", "b");
        assert!(!link(&conn, "a", "other", 7, "f").unwrap());
        assert!(link(&conn, "a", "soup", 7, "f").unwrap());
        assert_eq!(
            linked_recipe(&conn, "a", 7).unwrap(),
            Some(("soup".into(), "soup".into()))
        );
        assert!(linked_recipe(&conn, "b", 7).unwrap().is_none());
        assert!(link(&conn, "a", "stew", 7, "f").is_err());
        conn.execute("UPDATE foods SET deleted_at='now' WHERE id='soup'", [])
            .unwrap();
        assert!(linked_recipe(&conn, "a", 7).unwrap().is_none());
        assert!(link(&conn, "a", "stew", 7, "g").unwrap());
        assert!(link(&conn, "b", "other", 7, "f").unwrap());
    }

    #[test]
    fn checks_record_link_states_and_due_watchers_skip_recent_or_disabled_users() {
        let conn = crate::test_support::memory(&["a", "b", "c"]);
        for (user, disabled) in [("a", 0), ("b", 0), ("c", 1)] {
            conn.execute(
                "INSERT INTO auth_accounts(user_id,username,password_hash,disabled) VALUES (?1,?1,'x',?2)",
                params![user, disabled],
            )
            .unwrap();
            save_connection(&conn, user, "https://r.example/", "sealed", true).unwrap();
        }
        finish_check(&conn, "b", "").unwrap();
        assert_eq!(due_watchers(&conn).unwrap(), ["a"]);
        assert!(set_watch(&conn, "a", false).unwrap());
        assert!(due_watchers(&conn).unwrap().is_empty());
        recipe(&conn, "soup", "a");
        link(&conn, "a", "soup", 7, "f").unwrap();
        assert_eq!(links(&conn, "a").unwrap()[0].state, LinkState::Current);
        record_state(&conn, "a", "soup", LinkState::Changed).unwrap();
        record_state(&conn, "b", "soup", LinkState::Removed).unwrap();
        let saved = &links(&conn, "a").unwrap()[0];
        assert_eq!(saved.state, LinkState::Changed);
        assert!(saved.checked_at.is_some());
        assert!(links(&conn, "b").unwrap().is_empty());
    }

    #[test]
    fn pulled_updates_replace_older_ones_and_accepting_advances_the_baseline() {
        let mut conn = crate::test_support::memory(&["a", "b"]);
        recipe(&conn, "soup", "a");
        link(&conn, "a", "soup", 7, "old").unwrap();
        record_state(&conn, "a", "soup", LinkState::Changed).unwrap();
        assert_eq!(
            save_update(&conn, "b", "soup", "new", "{}", false).unwrap(),
            None
        );
        let first = save_update(&conn, "a", "soup", "new", "{}", false)
            .unwrap()
            .unwrap();
        let second = save_update(&conn, "a", "soup", "newer", "{\"name\":1}", true)
            .unwrap()
            .unwrap();
        assert!(pending_update(&conn, "a", &first).unwrap().is_none());
        assert!(pending_update(&conn, "b", &second).unwrap().is_none());
        let pending = pending_update(&conn, "a", &second).unwrap().unwrap();
        assert_eq!(
            (pending.fingerprint.as_str(), pending.revise_history),
            ("newer", true)
        );
        assert_eq!(
            links(&conn, "a").unwrap()[0].pending_update,
            Some(second.clone())
        );
        assert!(!accept_update(&mut conn, "b", &second, "soup").unwrap());
        assert!(!accept_update(&mut conn, "a", &second, "other").unwrap());
        assert!(accept_update(&mut conn, "a", &second, "soup").unwrap());
        let accepted = &links(&conn, "a").unwrap()[0];
        assert_eq!(accepted.fingerprint, "newer");
        assert_eq!(accepted.state, LinkState::Current);
        assert_eq!(accepted.pending_update, None);
        assert!(!accept_update(&mut conn, "a", &second, "soup").unwrap());
    }
}
