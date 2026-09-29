//! Reference targets from a weekday-specific imported nutrition program.

use rusqlite::{Connection, Error, OptionalExtension, Result, params};

#[derive(Debug, Clone, PartialEq)]
pub struct HistoricalTarget {
    pub program_date: String,
    /// Monday = 0, Sunday = 6.
    pub weekday: i32,
    pub calories: f64,
    pub fat_g: f64,
    pub protein_g: f64,
    pub carbohydrate_g: f64,
    pub expenditure_kcal: Option<f64>,
}

pub fn save(conn: &Connection, user_id: &str, target: &HistoricalTarget) -> Result<()> {
    let bad = || Error::InvalidParameterName("historical target".into());
    if target.program_date.is_empty()
        || !(0..=6).contains(&target.weekday)
        || [
            target.calories,
            target.fat_g,
            target.protein_g,
            target.carbohydrate_g,
        ]
        .iter()
        .any(|v| !v.is_finite() || *v < 0.0)
        || target.calories <= 0.0
        || target
            .expenditure_kcal
            .is_some_and(|v| !v.is_finite() || v <= 0.0)
    {
        return Err(bad());
    }
    conn.execute("INSERT INTO historical_targets(user_id,program_date,weekday,calories,fat_g,protein_g,carbohydrate_g,expenditure_kcal)
        VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
        ON CONFLICT(user_id,program_date,weekday) DO UPDATE SET
        calories=excluded.calories, fat_g=excluded.fat_g, protein_g=excluded.protein_g,
        carbohydrate_g=excluded.carbohydrate_g, expenditure_kcal=excluded.expenditure_kcal",
        params![user_id,target.program_date,target.weekday,target.calories,target.fat_g,
            target.protein_g,target.carbohydrate_g,target.expenditure_kcal])?;
    Ok(())
}

/// Most recent program update on/before `date`, for that weekday.
/// The last exported program is never projected beyond its final week.
pub fn for_date(
    conn: &Connection,
    user_id: &str,
    date: &str,
    weekday: i32,
) -> Result<Option<HistoricalTarget>> {
    conn.query_row("SELECT program_date,weekday,calories,fat_g,protein_g,carbohydrate_g,expenditure_kcal
        FROM historical_targets WHERE user_id=?1 AND weekday=?2 AND program_date<=?3
        AND ?3 <= date((SELECT max(program_date) FROM historical_targets WHERE user_id=?1), '+6 days')
        ORDER BY program_date DESC LIMIT 1", params![user_id,weekday,date], |row| Ok(HistoricalTarget {
            program_date: row.get(0)?, weekday: row.get(1)?, calories: row.get(2)?,
            fat_g: row.get(3)?, protein_g: row.get(4)?, carbohydrate_g: row.get(5)?,
            expenditure_kcal: row.get(6)?,
        })).optional()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_in_memory;

    #[test]
    fn retains_weekday_variation_without_extending_export_indefinitely() {
        let conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        let monday = HistoricalTarget {
            program_date: "2026-01-05".into(),
            weekday: 0,
            calories: 2000.0,
            fat_g: 60.0,
            protein_g: 120.0,
            carbohydrate_g: 245.0,
            expenditure_kcal: Some(2500.0),
        };
        save(&conn, "user", &monday).unwrap();
        let mut tuesday = monday.clone();
        tuesday.weekday = 1;
        tuesday.calories = 2200.0;
        save(&conn, "user", &tuesday).unwrap();
        assert_eq!(
            for_date(&conn, "user", "2026-01-06", 1).unwrap(),
            Some(tuesday)
        );
        assert!(for_date(&conn, "user", "2026-01-13", 1).unwrap().is_none());
    }
}
