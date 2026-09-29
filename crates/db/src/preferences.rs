//! Per-user display preference; canonical weights stay in kilograms.

use rusqlite::{Connection, Error, OptionalExtension, Result, params};
use tracker_core::units::WeightUnit;

pub fn weight_unit(conn: &Connection, user_id: &str) -> Result<WeightUnit> {
    let stored: Option<String> = conn
        .query_row(
            "SELECT weight_unit FROM preferences
        WHERE user_id = ?1 AND deleted_at IS NULL",
            [user_id],
            |row| row.get(0),
        )
        .optional()?;
    match stored.as_deref() {
        None | Some("kg") => Ok(WeightUnit::Kilogram),
        Some("lb") => Ok(WeightUnit::Pound),
        _ => Err(Error::InvalidParameterName("weight_unit".into())),
    }
}

pub fn set_weight_unit(conn: &Connection, user_id: &str, unit: WeightUnit) -> Result<()> {
    let value = match unit {
        WeightUnit::Kilogram => "kg",
        WeightUnit::Pound => "lb",
    };
    conn.execute(
        "INSERT INTO preferences(user_id, weight_unit) VALUES (?1, ?2)
        ON CONFLICT(user_id) DO UPDATE SET weight_unit = excluded.weight_unit,
        updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), deleted_at = NULL",
        params![user_id, value],
    )?;
    Ok(())
}

pub fn week_start(conn: &Connection, user_id: &str) -> Result<String> {
    Ok(conn.query_row(
        "SELECT week_start FROM preferences WHERE user_id=?1 AND deleted_at IS NULL",
        [user_id], |row| row.get(0),
    ).optional()?.unwrap_or_else(|| "monday".into()))
}

pub fn set_week_start(conn: &Connection, user_id: &str, start: &str) -> Result<()> {
    if !matches!(start, "monday" | "sunday") {
        return Err(Error::InvalidParameterName("week_start".into()));
    }
    conn.execute(
        "INSERT INTO preferences(user_id,weight_unit,week_start) VALUES (?1,'kg',?2)
         ON CONFLICT(user_id) DO UPDATE SET week_start=excluded.week_start,
         updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now'),deleted_at=NULL",
        params![user_id, start],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_in_memory;

    #[test]
    fn week_start_defaults_and_preserves_weight_unit() {
        let conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", []).unwrap();
        assert_eq!(week_start(&conn, "user").unwrap(), "monday");
        set_weight_unit(&conn, "user", WeightUnit::Pound).unwrap();
        set_week_start(&conn, "user", "sunday").unwrap();
        assert_eq!(week_start(&conn, "user").unwrap(), "sunday");
        assert_eq!(weight_unit(&conn, "user").unwrap(), WeightUnit::Pound);
        assert!(set_week_start(&conn, "user", "friday").is_err());
    }

    #[test]
    fn defaults_to_kg_and_preserves_canonical_weigh_ins() {
        let conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        assert_eq!(weight_unit(&conn, "user").unwrap(), WeightUnit::Kilogram);
        conn.execute(
            "INSERT INTO weigh_ins(id,user_id,measured_at,local_date,time_zone,kg)
            VALUES ('weight','user','2026-01-01T12:00:00Z','2026-01-01','UTC',80)",
            [],
        )
        .unwrap();
        set_weight_unit(&conn, "user", WeightUnit::Pound).unwrap();
        assert_eq!(weight_unit(&conn, "user").unwrap(), WeightUnit::Pound);
        let kg: f64 = conn
            .query_row("SELECT kg FROM weigh_ins WHERE id = 'weight'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(kg, 80.0);
    }
}
