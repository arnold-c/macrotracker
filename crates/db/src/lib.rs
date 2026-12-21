//! SQLite storage shared by the server and the importers.

pub mod catalogue_search;
pub mod custom_foods;
pub mod diary;
pub mod diary_recipes;
#[cfg(test)]
mod diary_recipes_tests;
pub mod foods;
pub mod goals;
pub mod historical_targets;
pub mod library;
pub mod personal_search;
pub mod preferences;
pub mod profile;
#[doc(hidden)]
pub mod program_history;
pub mod programs;
pub mod recipes;
pub mod reference_expenditure;
mod schema;
mod search_text;
pub mod sharing;
pub mod summary;
pub mod tandoor;
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
pub mod weigh_ins;

pub use rusqlite;

use rusqlite::{Connection, OpenFlags, Result, params};
use std::path::Path;
use tracker_core::nutrients::NUTRIENTS;

/// Opens (creating if needed) the database file and brings it up to date.
pub fn open(path: &Path) -> Result<Connection> {
    let conn = Connection::open(path)?;
    conn.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))?;
    prepare(conn)
}

/// Open an already-initialized database for a request without rerunning
/// migrations or writing the nutrient registry on every read.
/// The server must call `open` once at startup before accepting traffic.
pub fn open_existing(path: &Path) -> Result<Connection> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    conn.pragma_update(None, "foreign_keys", true)?;
    Ok(conn)
}

/// Whether a database has an owner, even one without recorded activity.
/// All personal records reference users; retaining inactive owners makes the
/// catalogue-import safety check conservative rather than category-dependent.
pub fn has_personal_data(conn: &Connection) -> Result<bool> {
    conn.query_row("SELECT EXISTS(SELECT 1 FROM users)", [], |row| row.get(0))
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
    fn diary_snapshots_and_local_dates_survive_reopening() {
        let conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO foods(id, source, name) VALUES ('food', 'custom', 'Banana')",
            [],
        )
        .unwrap();
        conn.execute("INSERT INTO log_entries(id, user_id, food_id, quantity, grams, eaten_at, local_date, time_zone)
                      VALUES ('entry', 'user', 'food', 1, 118, '2026-01-01T04:30:00Z', '2025-12-31', 'America/Toronto')", []).unwrap();
        conn.execute("INSERT INTO log_nutrients(entry_id, nutrient_key, amount) VALUES ('entry', 'energy', 105)", []).unwrap();
        conn.execute(
            "UPDATE foods SET name = 'Updated banana' WHERE id = 'food'",
            [],
        )
        .unwrap();
        let (date, energy): (String, f64) = conn.query_row(
            "SELECT e.local_date, n.amount FROM log_entries e JOIN log_nutrients n ON n.entry_id = e.id WHERE e.id = 'entry'",
            [], |row| Ok((row.get(0)?, row.get(1)?))).unwrap();
        assert_eq!(date, "2025-12-31");
        assert_eq!(energy, 105.0);
        assert!(conn.execute("INSERT INTO weigh_ins(id, user_id, measured_at, local_date, time_zone, kg)
            VALUES ('invalid', 'user', '2025-12-31T12:00:00Z', '2025-12-31', 'America/Toronto', -1)", []).is_err());
    }

    #[test]
    fn request_connections_do_not_create_missing_databases() {
        let dir = std::env::temp_dir().join(format!("tracker-missing-{}", uuid::Uuid::now_v7()));
        assert!(open_existing(&dir).is_err());
    }

    #[test]
    fn imported_diary_rows_have_unique_identity_per_user() {
        let conn = open_in_memory().unwrap();
        conn.execute_batch("INSERT INTO users(id) VALUES ('user');
            INSERT INTO foods(id,source,name) VALUES ('food','import','Historical food');
            INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone,import_key)
            VALUES ('a','user','food',1,100,'2026-01-01T12:00:00Z','2026-01-01','UTC','file:row:1');").unwrap();
        assert!(conn.execute("INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone,import_key)
            VALUES ('b','user','food',1,100,'2026-01-01T12:00:00Z','2026-01-01','UTC','file:row:1')", []).is_err());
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
