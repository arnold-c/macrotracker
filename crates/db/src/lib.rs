//! SQLite storage shared by the server and the importers.

pub mod foods;
mod schema;

pub use rusqlite;

use rusqlite::{Connection, Result, params};
use std::path::Path;
use tracker_core::nutrients::NUTRIENTS;

/// Opens (creating if needed) the database file and brings it up to date.
pub fn open(path: &Path) -> Result<Connection> {
    let conn = Connection::open(path)?;
    conn.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))?;
    prepare(conn)
}

/// Opens a fresh in-memory database, for tests.
pub fn open_in_memory() -> Result<Connection> {
    prepare(Connection::open_in_memory()?)
}

fn prepare(mut conn: Connection) -> Result<Connection> {
    conn.pragma_update(None, "foreign_keys", true)?;
    schema::migrate(&mut conn)?;
    seed_nutrients(&conn)?;
    Ok(conn)
}

/// Keeps the `nutrients` table in step with the registry in `core`.
fn seed_nutrients(conn: &Connection) -> Result<()> {
    let mut upsert = conn.prepare(
        "INSERT INTO nutrients (key, name, unit, display_order) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (key) DO UPDATE SET
           name = excluded.name, unit = excluded.unit, display_order = excluded.display_order",
    )?;
    for (order, nutrient) in NUTRIENTS.iter().enumerate() {
        upsert.execute(params![
            nutrient.key,
            nutrient.name,
            nutrient.unit.symbol(),
            order
        ])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeds_every_nutrient() {
        let conn = open_in_memory().unwrap();
        let count: usize = conn
            .query_row("SELECT count(*) FROM nutrients", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, NUTRIENTS.len());
    }

    #[test]
    fn reopening_is_idempotent() {
        let conn = open_in_memory().unwrap();
        let conn = prepare(conn).unwrap();
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, schema::MIGRATIONS.len() as i64);
    }
}
