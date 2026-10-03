//! Daily diary totals and logged-day completeness.

use rusqlite::{Connection, Result, params};

#[derive(Debug, Default, PartialEq)]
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

/// Sparse daily totals in an inclusive range, loaded with one statement.
/// Missing days have the default empty summary. Nutrients remain present only
/// when every live entry on that day contains that nutrient.
pub fn for_range_at(
    conn: &Connection,
    user_id: &str,
    from: &str,
    to: &str,
    today: &str,
) -> Result<std::collections::BTreeMap<String, DailySummary>> {
    let mut summaries = std::collections::BTreeMap::new();
    let mut stmt = conn.prepare_cached(
        "WITH entries AS (
            SELECT id,local_date FROM log_entries
            WHERE user_id=?1 AND deleted_at IS NULL AND local_date BETWEEN ?2 AND ?3
        ), counts AS (
            SELECT local_date,count(*) AS entry_count FROM entries GROUP BY local_date
        ), totals AS (
            SELECT e.local_date,n.nutrient_key,sum(n.amount) AS amount
            FROM entries e JOIN log_nutrients n ON n.entry_id=e.id
            GROUP BY e.local_date,n.nutrient_key
            HAVING count(*)=(SELECT entry_count FROM counts c WHERE c.local_date=e.local_date)
        ), dates AS (
            SELECT local_date FROM counts UNION
            SELECT local_date FROM logged_days WHERE user_id=?1 AND deleted_at IS NULL
                AND local_date BETWEEN ?2 AND ?3
        )
        SELECT d.local_date,coalesce(c.entry_count,0),l.complete,n.nutrient_key,n.amount
        FROM dates d LEFT JOIN counts c ON c.local_date=d.local_date
        LEFT JOIN logged_days l ON l.user_id=?1 AND l.local_date=d.local_date AND l.deleted_at IS NULL
        LEFT JOIN totals n ON n.local_date=d.local_date
        ORDER BY d.local_date,n.nutrient_key"
    )?;
    let rows = stmt.query_map(params![user_id, from, to], |row| {
        let key: Option<String> = row.get(3)?;
        let nutrient = match key {
            Some(key) => Some((key, row.get::<_, f64>(4)?)),
            None => None,
        };
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, u32>(1)?,
            row.get::<_, Option<bool>>(2)?,
            nutrient,
        ))
    })?;
    for row in rows {
        let (date, count, flag, nutrient) = row?;
        let summary = summaries
            .entry(date.clone())
            .or_insert_with(|| DailySummary {
                entry_count: count,
                logged: date.as_str() < today && count > 0 && flag != Some(false),
                incomplete: flag == Some(false),
                nutrients: vec![],
            });
        if let Some(nutrient) = nutrient {
            summary.nutrients.push(nutrient);
        }
    }
    Ok(summaries)
}

use rusqlite::OptionalExtension;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_in_memory;

    #[test]
    fn range_matches_per_day_with_one_query() {
        use rusqlite::trace::{TraceEvent, TraceEventCodes};
        use std::cell::Cell;
        thread_local! { static QUERIES: Cell<usize> = const { Cell::new(0) }; }
        fn trace(event: TraceEvent<'_>) {
            if let TraceEvent::Stmt(_, _) = event {
                QUERIES.with(|count| count.set(count.get() + 1));
            }
        }
        let conn = open_in_memory().unwrap();
        conn.execute_batch(
            "INSERT INTO users(id) VALUES ('user'),('other');
            INSERT INTO foods(id,source,name) VALUES ('food','custom','Food');",
        )
        .unwrap();
        for (id, user, date) in [
            ("a", "user", "2026-01-01"),
            ("b", "user", "2026-01-01"),
            ("incomplete", "user", "2026-01-02"),
            ("today", "user", "2026-01-03"),
            ("deleted", "user", "2026-01-01"),
            ("foreign", "other", "2026-01-01"),
            ("unknown", "user", "2026-01-04"),
            ("outside", "user", "2026-02-01"),
        ] {
            conn.execute("INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone)
                VALUES (?1,?2,'food',1,100,?3,?4,'UTC')",
                params![id,user,format!("{date}T12:00:00Z"),date]).unwrap();
            if id != "unknown" {
                conn.execute("INSERT INTO log_nutrients(entry_id,nutrient_key,amount) VALUES (?1,'energy',?2)",
                    params![id,if id=="a" { 0.0 } else { 200.125 }]).unwrap();
            }
        }
        conn.execute(
            "INSERT INTO log_nutrients(entry_id,nutrient_key,amount) VALUES ('a','protein',3)",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE log_entries SET deleted_at='gone' WHERE id='deleted'",
            [],
        )
        .unwrap();
        set_complete(&conn, "user", "2026-01-02", false).unwrap();
        set_complete(&conn, "user", "2026-01-03", true).unwrap();
        set_complete(&conn, "user", "2026-01-05", false).unwrap();
        set_complete(&conn, "user", "2026-01-06", true).unwrap();
        set_complete(&conn, "user", "2026-01-07", false).unwrap();
        conn.execute(
            "UPDATE logged_days SET deleted_at='gone' WHERE local_date='2026-01-07'",
            [],
        )
        .unwrap();
        let expected: Vec<_> = (1..=8)
            .map(|day| {
                let date = format!("2026-01-{day:02}");
                let summary = for_day_at(&conn, "user", &date, "2026-01-03").unwrap();
                (date, summary)
            })
            .collect();
        conn.trace_v2(TraceEventCodes::SQLITE_TRACE_STMT, Some(trace));
        QUERIES.with(|count| count.set(0));
        let range = for_range_at(&conn, "user", "2026-01-01", "2026-01-08", "2026-01-03").unwrap();
        assert_eq!(QUERIES.with(Cell::get), 1);
        for (date, summary) in expected {
            assert_eq!(
                range.get(&date).unwrap_or(&DailySummary::default()),
                &summary,
                "{date}"
            );
        }
        assert_eq!(
            range["2026-01-01"].nutrients,
            vec![("energy".into(), 200.125)]
        );
        assert!(range["2026-01-04"].nutrients.is_empty());
        assert!(
            for_range_at(&conn, "missing", "2026-01-01", "2026-01-08", "2026-01-03")
                .unwrap()
                .is_empty()
        );
        assert!(
            for_range_at(&conn, "user", "2026-03-01", "2026-03-31", "2026-01-03")
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn distinguishes_empty_missing_and_explicitly_complete_days() {
        let conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        assert_eq!(
            for_day_at(&conn, "user", "2026-01-01", "2026-01-02").unwrap(),
            DailySummary {
                entry_count: 0,
                logged: false,
                incomplete: false,
                nutrients: vec![],
            }
        );
        set_complete(&conn, "user", "2026-01-01", true).unwrap();
        assert!(
            !for_day_at(&conn, "user", "2026-01-01", "2026-01-02")
                .unwrap()
                .logged
        );
        set_complete(&conn, "user", "2026-01-01", false).unwrap();
        assert!(
            !for_day_at(&conn, "user", "2026-01-01", "2026-01-02")
                .unwrap()
                .logged
        );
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
            !for_day_at(&conn, "user", "2026-01-01", "2026-01-02")
                .unwrap()
                .nutrients
                .iter()
                .any(|(key, _)| key == "protein")
        );
        assert_eq!(
            for_day_at(&conn, "user", "2026-01-01", "2026-01-02")
                .unwrap()
                .nutrients,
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
        assert!(
            !for_day_at(&conn, "user", "2026-01-01", "2026-01-02")
                .unwrap()
                .logged
        );
        conn.execute(
            "UPDATE log_entries SET deleted_at = '2026-01-02' WHERE id = 'b'",
            [],
        )
        .unwrap();
        assert_eq!(
            for_day_at(&conn, "user", "2026-01-01", "2026-01-02")
                .unwrap()
                .nutrients,
            vec![("energy".into(), 100.0), ("protein".into(), 3.0)]
        );
    }
}
