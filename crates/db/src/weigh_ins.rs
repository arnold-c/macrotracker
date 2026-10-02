//! Timestamped weigh-ins tied to the phone's local calendar day.

use rusqlite::{Connection, Error, Result, params};
use uuid::Uuid;

#[derive(Debug)]
pub struct NewWeighIn<'a> {
    pub user_id: &'a str,
    pub measured_at: &'a str,
    pub local_date: &'a str,
    pub time_zone: &'a str,
    pub kg: f64,
}

#[derive(Debug, PartialEq, serde::Serialize)]
pub struct WeighIn {
    pub id: String,
    pub measured_at: String,
    pub local_date: String,
    pub kg: f64,
}

pub fn add(conn: &Connection, weigh_in: &NewWeighIn<'_>) -> Result<String> {
    if !weigh_in.kg.is_finite()
        || weigh_in.kg <= 0.0
        || weigh_in.measured_at.is_empty()
        || weigh_in.local_date.is_empty()
        || weigh_in.time_zone.is_empty()
    {
        return Err(Error::InvalidParameterName("weigh-in".into()));
    }
    let id = Uuid::now_v7().to_string();
    conn.execute(
        "INSERT INTO weigh_ins (id, user_id, measured_at, local_date, time_zone, kg)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            id,
            weigh_in.user_id,
            weigh_in.measured_at,
            weigh_in.local_date,
            weigh_in.time_zone,
            weigh_in.kg
        ],
    )?;
    Ok(id)
}

/// All live measurements in time order, including multiple on one day.
pub fn list(conn: &Connection, user_id: &str) -> Result<Vec<WeighIn>> {
    conn.prepare_cached(
        "SELECT id, measured_at, local_date, kg FROM weigh_ins
        WHERE user_id = ?1 AND deleted_at IS NULL ORDER BY local_date, measured_at, id",
    )?
    .query_map([user_id], |row| {
        Ok(WeighIn {
            id: row.get(0)?,
            measured_at: row.get(1)?,
            local_date: row.get(2)?,
            kg: row.get(3)?,
        })
    })?
    .collect()
}

/// Repeat-import identity includes owner, timestamp and the recorded zone.
/// Deliberately includes tombstones, as the original import check did.
pub fn exists_at(
    conn: &Connection,
    user_id: &str,
    measured_at: &str,
    time_zone: &str,
) -> Result<bool> {
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM weigh_ins WHERE user_id=?1 AND measured_at=?2 AND time_zone=?3)",
        params![user_id, measured_at, time_zone],
        |row| row.get(0),
    )
}

pub fn update(conn: &Connection, id: &str, weigh_in: &NewWeighIn<'_>) -> Result<bool> {
    if !weigh_in.kg.is_finite()
        || weigh_in.kg <= 0.0
        || weigh_in.measured_at.is_empty()
        || weigh_in.local_date.is_empty()
        || weigh_in.time_zone.is_empty()
    {
        return Err(Error::InvalidParameterName("weigh-in".into()));
    }
    Ok(conn.execute(
        "UPDATE weigh_ins SET measured_at = ?1, local_date = ?2, time_zone = ?3, kg = ?4,
         updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         WHERE id = ?5 AND user_id = ?6 AND deleted_at IS NULL",
        params![
            weigh_in.measured_at,
            weigh_in.local_date,
            weigh_in.time_zone,
            weigh_in.kg,
            id,
            weigh_in.user_id
        ],
    )? != 0)
}

pub fn delete(conn: &Connection, user_id: &str, id: &str) -> Result<bool> {
    Ok(conn.execute(
        "UPDATE weigh_ins SET deleted_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
        updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
        WHERE id = ?1 AND user_id = ?2 AND deleted_at IS NULL",
        params![id, user_id],
    )? != 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_in_memory;

    #[test]
    fn saves_local_day_and_only_deletes_own_measurement() {
        let conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('a'), ('b')", [])
            .unwrap();
        let new = NewWeighIn {
            user_id: "a",
            measured_at: "2026-01-01T04:30:00Z",
            local_date: "2025-12-31",
            time_zone: "America/Toronto",
            kg: 80.2,
        };
        let id = add(&conn, &new).unwrap();
        assert_eq!(list(&conn, "a").unwrap()[0].local_date, "2025-12-31");
        assert!(list(&conn, "b").unwrap().is_empty());
        assert!(exists_at(&conn, "a", new.measured_at, new.time_zone).unwrap());
        assert!(!exists_at(&conn, "b", new.measured_at, new.time_zone).unwrap());
        assert!(!exists_at(&conn, "a", new.measured_at, "UTC").unwrap());
        assert!(!delete(&conn, "b", &id).unwrap());
        assert!(delete(&conn, "a", &id).unwrap());
        assert!(exists_at(&conn, "a", new.measured_at, new.time_zone).unwrap());
        assert!(!delete(&conn, "a", &id).unwrap());
        assert!(list(&conn, "a").unwrap().is_empty());
        assert!(
            add(
                &conn,
                &NewWeighIn {
                    kg: f64::NAN,
                    ..new
                }
            )
            .is_err()
        );
    }
}
