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
}
