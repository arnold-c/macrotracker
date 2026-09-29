//! Imported MacroFactor daily expenditure is reference data only.
use rusqlite::{Connection, Result, params};

pub fn save(conn: &Connection, user_id: &str, date: &str, kcal: f64) -> Result<()> {
    conn.execute(
        "INSERT INTO reference_expenditure(user_id,local_date,kcal) VALUES (?1,?2,?3)
        ON CONFLICT(user_id,local_date) DO UPDATE SET kcal=excluded.kcal",
        params![user_id, date, kcal],
    )?;
    Ok(())
}

pub fn through(conn: &Connection, user_id: &str, end: &str) -> Result<Vec<(String, f64)>> {
    conn.prepare_cached(
        "SELECT local_date,kcal FROM reference_expenditure
        WHERE user_id=?1 AND local_date<=?2 ORDER BY local_date",
    )?
    .query_map(params![user_id, end], |row| Ok((row.get(0)?, row.get(1)?)))?
    .collect()
}
