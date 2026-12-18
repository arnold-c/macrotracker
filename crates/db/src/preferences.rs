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
    Ok(conn
        .query_row(
            "SELECT week_start FROM preferences WHERE user_id=?1 AND deleted_at IS NULL",
            [user_id],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or_else(|| "monday".into()))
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

pub fn diary_show_all_hours(conn: &Connection, user_id: &str) -> Result<bool> {
    Ok(conn
        .query_row(
            "SELECT diary_show_all_hours FROM preferences WHERE user_id=?1 AND deleted_at IS NULL",
            [user_id],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or(false))
}

pub fn set_diary_show_all_hours(conn: &Connection, user_id: &str, show: bool) -> Result<()> {
    conn.execute(
        "INSERT INTO preferences(user_id,weight_unit,diary_show_all_hours) VALUES (?1,'kg',?2)
         ON CONFLICT(user_id) DO UPDATE SET diary_show_all_hours=excluded.diary_show_all_hours,
         updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now'),deleted_at=NULL",
        params![user_id, show],
    )?;
    Ok(())
}

/// The legacy preference remains the desktop value; unset mobile values inherit it.
pub fn diary_show_all_hours_mobile(conn: &Connection, user_id: &str) -> Result<bool> {
    Ok(conn
        .query_row(
            "SELECT COALESCE(diary_show_all_hours_mobile,diary_show_all_hours)
         FROM preferences WHERE user_id=?1 AND deleted_at IS NULL",
            [user_id],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or(false))
}

pub fn set_diary_show_all_hours_mobile(conn: &Connection, user_id: &str, show: bool) -> Result<()> {
    conn.execute(
        "INSERT INTO preferences(user_id,weight_unit,diary_show_all_hours_mobile) VALUES (?1,'kg',?2)
         ON CONFLICT(user_id) DO UPDATE SET diary_show_all_hours_mobile=excluded.diary_show_all_hours_mobile,
         updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now'),deleted_at=NULL",
        params![user_id, show],
    )?;
    Ok(())
}

pub fn diary_hour_range(conn: &Connection, user_id: &str) -> Result<(u8, u8)> {
    Ok(conn.query_row(
        "SELECT diary_start_hour,diary_end_hour FROM preferences WHERE user_id=?1 AND deleted_at IS NULL",
        [user_id], |row| Ok((row.get(0)?, row.get(1)?)),
    ).optional()?.unwrap_or((0, 23)))
}

pub fn set_diary_hour_range(conn: &Connection, user_id: &str, start: u8, end: u8) -> Result<()> {
    if start > 23 || end > 23 {
        return Err(Error::InvalidParameterName("diary_hour_range".into()));
    }
    conn.execute(
        "INSERT INTO preferences(user_id,weight_unit,diary_start_hour,diary_end_hour) VALUES (?1,'kg',?2,?3)
         ON CONFLICT(user_id) DO UPDATE SET diary_start_hour=excluded.diary_start_hour,
         diary_end_hour=excluded.diary_end_hour,
         updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now'),deleted_at=NULL",
        params![user_id, start, end],
    )?;
    Ok(())
}

/// Largest colour-scheme document accepted, in bytes of JSON text.
pub const MAX_COLOUR_SCHEMES_BYTES: usize = 65_536;

/// The web app's colour schemes as stored JSON text, if any were saved.
pub fn colour_schemes(conn: &Connection, user_id: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT colour_schemes FROM preferences WHERE user_id=?1 AND deleted_at IS NULL",
            [user_id],
            |row| row.get(0),
        )
        .optional()?
        .flatten())
}

pub fn set_colour_schemes(conn: &Connection, user_id: &str, json: &str) -> Result<()> {
    if json.len() > MAX_COLOUR_SCHEMES_BYTES {
        return Err(Error::InvalidParameterName("colour_schemes".into()));
    }
    conn.execute(
        "INSERT INTO preferences(user_id,weight_unit,colour_schemes) VALUES (?1,'kg',?2)
         ON CONFLICT(user_id) DO UPDATE SET colour_schemes=excluded.colour_schemes,
         updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now'),deleted_at=NULL",
        params![user_id, json],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_in_memory;

    #[test]
    fn colour_schemes_are_owner_scoped_and_preserve_other_preferences() {
        let conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user'), ('other')", [])
            .unwrap();
        assert_eq!(colour_schemes(&conn, "user").unwrap(), None);
        set_week_start(&conn, "user", "sunday").unwrap();
        set_colour_schemes(&conn, "user", r#"{"custom":[]}"#).unwrap();
        assert_eq!(
            colour_schemes(&conn, "user").unwrap().as_deref(),
            Some(r#"{"custom":[]}"#)
        );
        assert_eq!(colour_schemes(&conn, "other").unwrap(), None);
        assert_eq!(week_start(&conn, "user").unwrap(), "sunday");
        set_weight_unit(&conn, "user", WeightUnit::Pound).unwrap();
        assert!(colour_schemes(&conn, "user").unwrap().is_some());
    }

    #[test]
    fn colour_schemes_must_be_bounded_json() {
        let conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        assert!(set_colour_schemes(&conn, "user", "not json").is_err());
        let huge = format!(r#"{{"x":"{}"}}"#, "a".repeat(MAX_COLOUR_SCHEMES_BYTES));
        assert!(set_colour_schemes(&conn, "user", &huge).is_err());
        assert_eq!(colour_schemes(&conn, "user").unwrap(), None);
    }

    #[test]
    fn mobile_hours_are_independent_and_owner_scoped() {
        let conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user'), ('other')", [])
            .unwrap();
        assert!(!diary_show_all_hours_mobile(&conn, "user").unwrap());
        set_diary_show_all_hours(&conn, "user", true).unwrap();
        assert!(diary_show_all_hours_mobile(&conn, "user").unwrap());
        set_diary_show_all_hours_mobile(&conn, "user", false).unwrap();
        assert!(diary_show_all_hours(&conn, "user").unwrap());
        assert!(!diary_show_all_hours_mobile(&conn, "user").unwrap());
        set_diary_show_all_hours_mobile(&conn, "user", true).unwrap();
        set_diary_show_all_hours(&conn, "user", false).unwrap();
        assert!(diary_show_all_hours_mobile(&conn, "user").unwrap());
        assert!(!diary_show_all_hours_mobile(&conn, "other").unwrap());
    }

    #[test]
    fn diary_range_defaults_validates_and_preserves_preferences() {
        let conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user'), ('other')", [])
            .unwrap();
        assert_eq!(diary_hour_range(&conn, "user").unwrap(), (0, 23));
        set_weight_unit(&conn, "user", WeightUnit::Pound).unwrap();
        set_week_start(&conn, "user", "sunday").unwrap();
        set_diary_show_all_hours(&conn, "user", true).unwrap();
        set_diary_hour_range(&conn, "user", 7, 0).unwrap();
        assert_eq!(diary_hour_range(&conn, "user").unwrap(), (7, 0));
        assert_eq!(diary_hour_range(&conn, "other").unwrap(), (0, 23));
        assert_eq!(weight_unit(&conn, "user").unwrap(), WeightUnit::Pound);
        assert_eq!(week_start(&conn, "user").unwrap(), "sunday");
        assert!(diary_show_all_hours(&conn, "user").unwrap());
        assert!(set_diary_hour_range(&conn, "user", 24, 0).is_err());
        assert!(set_diary_hour_range(&conn, "user", 7, 24).is_err());
        set_diary_show_all_hours(&conn, "user", false).unwrap();
        assert_eq!(diary_hour_range(&conn, "user").unwrap(), (7, 0));
    }

    #[test]
    fn all_hours_defaults_off_and_preserves_other_preferences() {
        let conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user'), ('other')", [])
            .unwrap();
        assert!(!diary_show_all_hours(&conn, "user").unwrap());
        set_weight_unit(&conn, "user", WeightUnit::Pound).unwrap();
        set_week_start(&conn, "user", "sunday").unwrap();
        set_diary_show_all_hours(&conn, "user", true).unwrap();
        assert!(diary_show_all_hours(&conn, "user").unwrap());
        assert!(!diary_show_all_hours(&conn, "other").unwrap());
        assert_eq!(weight_unit(&conn, "user").unwrap(), WeightUnit::Pound);
        assert_eq!(week_start(&conn, "user").unwrap(), "sunday");
        set_weight_unit(&conn, "user", WeightUnit::Kilogram).unwrap();
        assert!(diary_show_all_hours(&conn, "user").unwrap());
        set_diary_show_all_hours(&conn, "user", false).unwrap();
        assert!(!diary_show_all_hours(&conn, "user").unwrap());
    }

    #[test]
    fn week_start_defaults_and_preserves_weight_unit() {
        let conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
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
