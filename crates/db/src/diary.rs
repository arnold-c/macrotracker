//! Timestamped diary entries with immutable nutrient snapshots.

use rusqlite::{Connection, Error, OptionalExtension, Result, params};
use uuid::Uuid;

#[derive(Debug)]
pub struct NewEntry<'a> {
    pub user_id: &'a str,
    pub food_id: &'a str,
    pub portion_id: &'a str,
    pub quantity: f64,
    pub eaten_at: &'a str,
    pub local_date: &'a str,
    pub time_zone: &'a str,
}

#[derive(Debug, PartialEq)]
pub struct Entry {
    pub id: String,
    pub food_id: String,
    pub grams: f64,
    pub eaten_at: String,
    pub local_date: String,
}

/// Record the amount and the food's current nutrients in one transaction.
/// The portion must belong to the selected food; editing that food later
/// cannot change previously logged nutrient amounts.
pub fn add_entry(conn: &mut Connection, entry: &NewEntry<'_>) -> Result<String> {
    if !entry.quantity.is_finite() || entry.quantity <= 0.0
        || entry.eaten_at.is_empty() || entry.local_date.is_empty() || entry.time_zone.is_empty() {
        return Err(Error::InvalidParameterName("entry amount or timestamp".into()));
    }
    let tx = conn.transaction()?;
    let portion_grams: f64 = tx.query_row(
        "SELECT p.grams FROM portions p JOIN foods f ON f.id = p.food_id
         WHERE p.id = ?1 AND p.food_id = ?2 AND p.deleted_at IS NULL AND f.deleted_at IS NULL",
        params![entry.portion_id, entry.food_id], |row| row.get(0))?;
    let grams = tracker_core::portions::portion_grams(portion_grams, entry.quantity)
        .filter(|g| *g > 0.0).ok_or_else(|| Error::InvalidParameterName("quantity".into()))?;
    let id = Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO log_entries (id, user_id, food_id, portion_id, quantity, grams, eaten_at, local_date, time_zone)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![id, entry.user_id, entry.food_id, entry.portion_id, entry.quantity, grams,
            entry.eaten_at, entry.local_date, entry.time_zone])?;
    tx.execute(
        "INSERT INTO log_nutrients (entry_id, nutrient_key, amount)
         SELECT ?1, nutrient_key, amount_per_100g * ?2 / 100.0
         FROM food_nutrients WHERE food_id = ?3",
        params![id, grams, entry.food_id])?;
    tx.commit()?;
    Ok(id)
}

pub fn entries_for_day(conn: &Connection, user_id: &str, local_date: &str) -> Result<Vec<Entry>> {
    conn.prepare_cached(
        "SELECT id, food_id, grams, eaten_at, local_date FROM log_entries
         WHERE user_id = ?1 AND local_date = ?2 AND deleted_at IS NULL ORDER BY eaten_at, id",
    )?.query_map(params![user_id, local_date], |row| {
        Ok(Entry { id: row.get(0)?, food_id: row.get(1)?, grams: row.get(2)?,
            eaten_at: row.get(3)?, local_date: row.get(4)? })
    })?.collect()
}

/// Change an entry's portion or quantity without re-reading the food's
/// current nutrient profile. Scale its historical snapshot by mass instead.
/// Returns false when the entry is absent or belongs to another user.
pub fn update_amount(conn: &mut Connection, user_id: &str, id: &str,
    portion_id: &str, quantity: f64) -> Result<bool> {
    if !quantity.is_finite() || quantity <= 0.0 {
        return Err(Error::InvalidParameterName("quantity".into()));
    }
    let tx = conn.transaction()?;
    let entry: Option<(String, f64)> = tx.query_row(
        "SELECT food_id, grams FROM log_entries WHERE id = ?1 AND user_id = ?2 AND deleted_at IS NULL",
        params![id, user_id], |row| Ok((row.get(0)?, row.get(1)?))).optional()?;
    let Some((food_id, old_grams)) = entry else { return Ok(false); };
    let grams_per_portion: f64 = tx.query_row(
        "SELECT grams FROM portions WHERE id = ?1 AND food_id = ?2 AND deleted_at IS NULL",
        params![portion_id, food_id], |row| row.get(0))?;
    let grams = tracker_core::portions::portion_grams(grams_per_portion, quantity)
        .filter(|g| *g > 0.0).ok_or_else(|| Error::InvalidParameterName("quantity".into()))?;
    tx.execute("UPDATE log_entries SET portion_id = ?1, quantity = ?2, grams = ?3,
        updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?4",
        params![portion_id, quantity, grams, id])?;
    tx.execute("UPDATE log_nutrients SET amount = amount * ?1 / ?2 WHERE entry_id = ?3",
        params![grams, old_grams, id])?;
    tx.commit()?;
    Ok(true)
}

/// Tombstone an entry belonging to this user; return whether one was found.
pub fn delete_entry(conn: &Connection, user_id: &str, id: &str) -> Result<bool> {
    Ok(conn.execute("UPDATE log_entries SET deleted_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
        updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
        WHERE id = ?1 AND user_id = ?2 AND deleted_at IS NULL", params![id, user_id])? != 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{foods::{self, NewFood, NewPortion}, open_in_memory};
    use tracker_core::food::FoodSource;

    #[test]
    fn logs_snapshot_and_respects_ownership() {
        let mut conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('a'), ('b')", []).unwrap();
        let food = foods::insert_food(&conn, &NewFood {
            source: FoodSource::Custom, source_id: None, name: "Banana".into(), brand: None,
            aliases: None, nutrients: vec![("energy", 100.0)],
            portions: vec![NewPortion { name: "1 medium".into(), grams: 120.0, is_label_serving: false }],
            barcodes: vec![],
        }).unwrap().unwrap();
        let portion = foods::portions(&conn, &food).unwrap().remove(0).id;
        let entry = NewEntry { user_id: "a", food_id: &food, portion_id: &portion, quantity: 1.5,
            eaten_at: "2026-01-01T04:30:00Z", local_date: "2025-12-31", time_zone: "America/Toronto" };
        let id = add_entry(&mut conn, &entry).unwrap();
        assert_eq!(entries_for_day(&conn, "a", "2025-12-31").unwrap()[0].grams, 180.0);
        foods::set_nutrient(&conn, &food, "energy", 200.0).unwrap();
        let kcal: f64 = conn.query_row("SELECT amount FROM log_nutrients WHERE entry_id = ?1 AND nutrient_key = 'energy'", [&id], |r| r.get(0)).unwrap();
        assert_eq!(kcal, 180.0);
        assert!(!update_amount(&mut conn, "b", &id, &portion, 2.0).unwrap());
        assert!(update_amount(&mut conn, "a", &id, &portion, 2.0).unwrap());
        let kcal: f64 = conn.query_row("SELECT amount FROM log_nutrients WHERE entry_id = ?1 AND nutrient_key = 'energy'", [&id], |r| r.get(0)).unwrap();
        assert_eq!(kcal, 240.0, "scales the original 100 kcal per 100 g snapshot");
        assert!(!delete_entry(&conn, "b", &id).unwrap());
        assert!(delete_entry(&conn, "a", &id).unwrap());
        assert!(entries_for_day(&conn, "a", "2025-12-31").unwrap().is_empty());
    }
}
