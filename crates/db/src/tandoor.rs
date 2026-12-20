//! Per-user Tandoor connections (ADR 0012). Tokens arrive already sealed;
//! this module never sees a plaintext credential.
use rusqlite::{Connection, OptionalExtension, Result, params};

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
    Ok(conn.execute(
        "INSERT INTO tandoor_links(food_id,user_id,tandoor_id,fingerprint)
         SELECT ?1,?2,?3,?4 WHERE EXISTS(SELECT 1 FROM foods WHERE id=?1 AND user_id=?2
           AND source='recipe' AND deleted_at IS NULL)",
        params![food_id, user_id, tandoor_id, fingerprint],
    )? > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
