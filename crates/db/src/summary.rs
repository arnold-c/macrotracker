//! Daily diary totals and logged-day completeness.

use rusqlite::{Connection, Result, params};

#[derive(Debug, PartialEq)]
pub struct DailySummary {
    pub entry_count: u32,
    /// Explicitly incomplete days and empty, unmarked days are missing data.
    pub logged: bool,
    /// Whether the user explicitly marked this day incomplete.
    pub incomplete: bool,
    /// A nutrient is present only if every entry has a known amount.
    pub nutrients: Vec<(String, f64)>,
}

/// Store an explicit incomplete flag (also accepts legacy complete markers).
/// Empty days and today never contribute intake, regardless of the flag.
pub fn set_complete(conn: &Connection, user_id: &str, date: &str, complete: bool) -> Result<()> {
    conn.execute(
        "INSERT INTO logged_days (user_id, local_date, complete) VALUES (?1, ?2, ?3)
        ON CONFLICT(user_id, local_date) DO UPDATE SET complete = excluded.complete,
        updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), deleted_at = NULL",
        params![user_id, date, complete],
    )?;
    Ok(())
}

pub fn clear_override(conn: &Connection, user_id: &str, date: &str) -> Result<()> {
    conn.execute(
        "DELETE FROM logged_days WHERE user_id=?1 AND local_date=?2",
        params![user_id, date],
    )?;
    Ok(())
}

pub fn for_day(conn: &Connection, user_id: &str, date: &str) -> Result<DailySummary> {
    for_day_at(
        conn,
        user_id,
        date,
        &chrono::Utc::now().date_naive().to_string(),
    )
}

/// `today` is the phone's local date when available.
pub fn for_day_at(
    conn: &Connection,
    user_id: &str,
    date: &str,
    today: &str,
) -> Result<DailySummary> {
    let entry_count: u32 = conn.query_row(
        "SELECT count(*) FROM log_entries
        WHERE user_id = ?1 AND local_date = ?2 AND deleted_at IS NULL",
        params![user_id, date],
        |row| row.get(0),
    )?;
    let flag: Option<bool> = conn
        .query_row(
            "SELECT complete FROM logged_days
        WHERE user_id = ?1 AND local_date = ?2 AND deleted_at IS NULL",
            params![user_id, date],
            |row| row.get(0),
        )
        .optional()?;
    let nutrients = conn
        .prepare_cached(
            "SELECT n.nutrient_key, sum(n.amount) FROM log_entries e
        JOIN log_nutrients n ON n.entry_id = e.id
        WHERE e.user_id = ?1 AND e.local_date = ?2 AND e.deleted_at IS NULL
        GROUP BY n.nutrient_key HAVING count(*) = ?3 ORDER BY n.nutrient_key",
        )?
        .query_map(params![user_id, date, entry_count], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?
        .collect::<Result<Vec<_>>>()?;
    Ok(DailySummary {
        entry_count,
        logged: date < today && entry_count > 0 && flag != Some(false),
        incomplete: flag == Some(false),
        nutrients,
    })
}

use rusqlite::OptionalExtension;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_in_memory;

    #[test]
    fn distinguishes_empty_missing_and_explicitly_complete_days() {
        let conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        assert_eq!(
            for_day(&conn, "user", "2026-01-01").unwrap(),
            DailySummary {
                entry_count: 0,
                logged: false,
                incomplete: false,
                nutrients: vec![],
            }
        );
        set_complete(&conn, "user", "2026-01-01", true).unwrap();
        assert!(!for_day(&conn, "user", "2026-01-01").unwrap().logged);
        set_complete(&conn, "user", "2026-01-01", false).unwrap();
        assert!(!for_day(&conn, "user", "2026-01-01").unwrap().logged);
    }

    #[test]
    fn totals_ignore_deleted_entries_and_keep_incomplete_days_excluded() {
        let conn = open_in_memory().unwrap();
        conn.execute_batch(
            "INSERT INTO users(id) VALUES ('user');
            INSERT INTO foods(id,source,name) VALUES ('food','custom','Food');
            INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone)
            VALUES ('a','user','food',1,100,'2026-01-01T12:00:00Z','2026-01-01','UTC'),
                   ('b','user','food',1,100,'2026-01-01T14:00:00Z','2026-01-01','UTC');
            INSERT INTO log_nutrients(entry_id,nutrient_key,amount) VALUES
            ('a','energy',100), ('b','energy',200), ('a','protein',3);",
        )
        .unwrap();
        assert!(
            !for_day(&conn, "user", "2026-01-01")
                .unwrap()
                .nutrients
                .iter()
                .any(|(key, _)| key == "protein")
        );
        assert_eq!(
            for_day(&conn, "user", "2026-01-01").unwrap().nutrients,
            vec![("energy".into(), 300.0)]
        );
        assert!(
            for_day_at(&conn, "user", "2026-01-01", "2026-01-02")
                .unwrap()
                .logged
        );
        assert!(
            !for_day_at(&conn, "user", "2026-01-01", "2026-01-01")
                .unwrap()
                .logged
        );
        set_complete(&conn, "user", "2026-01-01", false).unwrap();
        assert!(!for_day(&conn, "user", "2026-01-01").unwrap().logged);
        conn.execute(
            "UPDATE log_entries SET deleted_at = '2026-01-02' WHERE id = 'b'",
            [],
        )
        .unwrap();
        assert_eq!(
            for_day(&conn, "user", "2026-01-01").unwrap().nutrients,
            vec![("energy".into(), 100.0), ("protein".into(), 3.0)]
        );
    }
}
