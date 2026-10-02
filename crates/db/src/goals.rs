//! Versioned goals and stored weekly check-in targets.

use rusqlite::{Connection, Error, OptionalExtension, Result, params};
use tracker_core::targets::{MacroStrategy, Targets};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Goal {
    pub id: String,
    pub rate_kg_week: f64,
    pub rate_percent_week: Option<f64>,
    pub protein_g_kg: f64,
    pub fat_g_kg: f64,
    pub started_on: Option<String>,
    pub prior_mean: Option<f64>,
    pub prior_sd: Option<f64>,
    pub target_weight_kg: Option<f64>,
}

pub fn current(conn: &Connection, user_id: &str) -> Result<Option<Goal>> {
    conn.query_row("SELECT id, rate_kg_week, protein_g_kg, fat_g_kg, rate_percent_week, started_on, prior_mean, prior_sd, target_weight_kg FROM goals
        WHERE user_id = ?1 AND deleted_at IS NULL AND superseded=0 AND ended_on IS NULL ORDER BY started_on DESC, id DESC LIMIT 1",
        [user_id], |row| Ok(Goal { id: row.get(0)?, rate_kg_week: row.get(1)?,
            protein_g_kg: row.get(2)?, fat_g_kg: row.get(3)?, rate_percent_week: row.get(4)?,
            started_on: row.get(5)?, prior_mean: row.get(6)?, prior_sd: row.get(7)?, target_weight_kg: row.get(8)? })).optional()
}

/// Start a new goal without erasing old targets' references to prior goals.
pub fn set_goal(
    conn: &mut Connection,
    user_id: &str,
    rate_kg_week: f64,
    protein_g_kg: f64,
    fat_g_kg: f64,
) -> Result<String> {
    set_goal_with_rate(
        conn,
        user_id,
        rate_kg_week,
        None,
        protein_g_kg,
        fat_g_kg,
        None,
        None,
        None,
    )
}

/// A signed percentage of trend body weight each week (loss is negative).
pub fn set_percent_goal(
    conn: &mut Connection,
    user_id: &str,
    rate_percent_week: f64,
    protein_g_kg: f64,
    fat_g_kg: f64,
) -> Result<String> {
    set_goal_with_rate(
        conn,
        user_id,
        0.0,
        Some(rate_percent_week),
        protein_g_kg,
        fat_g_kg,
        None,
        None,
        None,
    )
}

/// A new user-confirmed program replaces the active goal, with a fresh
/// normal prior and an explicit local start date. Earlier evidence is ignored.
pub fn start_program(
    conn: &mut Connection,
    user_id: &str,
    rate_kg_week: Option<f64>,
    rate_percent_week: Option<f64>,
    protein_g_kg: f64,
    fat_g_kg: f64,
    started_on: &str,
    prior: tracker_core::expenditure::Prior,
) -> Result<String> {
    start_program_with_target(
        conn,
        user_id,
        rate_kg_week,
        rate_percent_week,
        protein_g_kg,
        fat_g_kg,
        started_on,
        prior,
        None,
    )
}

/// Start a program with an optional absolute target, in canonical kilograms.
pub fn start_program_with_target(
    conn: &mut Connection,
    user_id: &str,
    rate_kg_week: Option<f64>,
    rate_percent_week: Option<f64>,
    protein_g_kg: f64,
    fat_g_kg: f64,
    started_on: &str,
    prior: tracker_core::expenditure::Prior,
    target_weight_kg: Option<f64>,
) -> Result<String> {
    if rate_kg_week.is_some() == rate_percent_week.is_some()
        || chrono::NaiveDate::parse_from_str(started_on, "%Y-%m-%d").is_err()
        || started_on <= "0001-01-01"
        || tracker_core::expenditure::Prior::new(prior.mean, prior.sd).is_none()
    {
        return Err(Error::InvalidParameterName("program".into()));
    }
    set_goal_with_rate(
        conn,
        user_id,
        rate_kg_week.unwrap_or(0.0),
        rate_percent_week,
        protein_g_kg,
        fat_g_kg,
        Some(started_on),
        Some(prior),
        target_weight_kg,
    )
}

fn set_goal_with_rate(
    conn: &mut Connection,
    user_id: &str,
    rate_kg_week: f64,
    rate_percent_week: Option<f64>,
    protein_g_kg: f64,
    fat_g_kg: f64,
    started_on: Option<&str>,
    prior: Option<tracker_core::expenditure::Prior>,
    target_weight_kg: Option<f64>,
) -> Result<String> {
    if [rate_kg_week, protein_g_kg, fat_g_kg]
        .iter()
        .any(|v| !v.is_finite())
        || rate_percent_week.is_some_and(|v| !v.is_finite())
        || target_weight_kg.is_some_and(|v| !v.is_finite() || v <= 0.0)
        || protein_g_kg < 0.0
        || fat_g_kg < 0.0
    {
        return Err(Error::InvalidParameterName("goal".into()));
    }
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let previous = current(&tx, user_id)?;
    if let Some(start) = started_on {
        if previous
            .as_ref()
            .and_then(|g| g.started_on.as_deref())
            .is_some_and(|date| date >= start)
        {
            return Err(Error::InvalidParameterName(
                "New program must start after the current program's start date".into(),
            ));
        }
        tx.execute(
            "UPDATE goals SET ended_on=date(?2,'-1 day'),
            updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')
            WHERE user_id=?1 AND superseded=0 AND deleted_at IS NULL
              AND ended_on IS NULL AND started_on IS NOT NULL",
            params![user_id, start],
        )?;
    }
    // A configuration replacement retains identity and saved targets without
    // pretending the superseded version occupied a backwards/zero-day interval.
    tx.execute(
        "UPDATE goals SET superseded=1,started_on=NULL,ended_on=NULL,
        updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')
        WHERE user_id=?1 AND superseded=0 AND deleted_at IS NULL AND ended_on IS NULL",
        [user_id],
    )?;
    let coverage = crate::programs::first_recorded_day(&tx, user_id)?;
    let started_on = started_on.or(coverage.as_deref());
    let id = Uuid::now_v7().to_string();
    tx.execute("INSERT INTO goals(id,user_id,rate_kg_week,protein_g_kg,fat_g_kg,rate_percent_week,started_on,prior_mean,prior_sd,target_weight_kg)
        VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)", params![id,user_id,rate_kg_week,protein_g_kg,fat_g_kg,rate_percent_week,
            started_on,prior.map(|p| p.mean),prior.map(|p| p.sd),target_weight_kg])?;
    tx.commit()?;
    Ok(id)
}

#[derive(Debug, PartialEq)]
pub struct WeeklyTarget {
    pub week_start: String,
    pub calories: f64,
    pub protein_g: f64,
    pub fat_g: f64,
    pub carbohydrate_g: f64,
    pub fibre_g: f64,
}

/// Compute and persist a historical week-boundary check-in. Repeating it
/// updates only this program's target, preserving other programs/weeks.
pub fn check_in(
    conn: &Connection,
    user_id: &str,
    monday: &str,
    expenditure_kcal: f64,
    trend_kg: f64,
) -> Result<WeeklyTarget> {
    check_in_at(conn, user_id, monday, monday, expenditure_kcal, trend_kg)
}

/// A current-week check-in uses the program active on the calculation date,
/// even when it began after the calendar week boundary.
pub fn check_in_at(
    conn: &Connection,
    user_id: &str,
    week_start: &str,
    as_of: &str,
    expenditure_kcal: f64,
    trend_kg: f64,
) -> Result<WeeklyTarget> {
    let goal = crate::programs::for_date(conn, user_id, as_of)?
        .and_then(|p| p.goal)
        .ok_or(Error::QueryReturnedNoRows)?;
    let rate_kg_week = goal
        .rate_percent_week
        .map_or(goal.rate_kg_week, |percent| trend_kg * percent / 100.0);
    let Targets {
        calories,
        protein_g,
        fat_g,
        carbohydrate_g,
        fibre_g,
    } = tracker_core::targets::weekly_targets(
        expenditure_kcal,
        rate_kg_week,
        trend_kg,
        MacroStrategy {
            protein_g_per_kg: goal.protein_g_kg,
            fat_g_per_kg: goal.fat_g_kg,
            ..MacroStrategy::default()
        },
    )
    .ok_or_else(|| Error::InvalidParameterName("unachievable target".into()))?;
    conn.execute("INSERT INTO targets(id,user_id,goal_id,week_start,calories,protein_g,fat_g,carbohydrate_g,fibre_g)
        VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)
        ON CONFLICT(user_id,goal_id,week_start) DO UPDATE SET
        calories=excluded.calories, protein_g=excluded.protein_g, fat_g=excluded.fat_g,
        carbohydrate_g=excluded.carbohydrate_g, fibre_g=excluded.fibre_g,
        updated_at=strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), deleted_at=NULL",
        params![Uuid::now_v7().to_string(),user_id,goal.id,week_start,calories,protein_g,fat_g,carbohydrate_g,fibre_g])?;
    Ok(WeeklyTarget {
        week_start: week_start.into(),
        calories,
        protein_g,
        fat_g,
        carbohydrate_g,
        fibre_g,
    })
}

/// Most recently updated target for a week. Date-specific diary/report
/// callers must use `for_program_week` with the program covering their date.
pub fn for_week(conn: &Connection, user_id: &str, monday: &str) -> Result<Option<WeeklyTarget>> {
    find_week_target(conn, user_id, monday, None)
}

/// Return only the requested program's confirmed target for this week.
pub fn for_program_week(
    conn: &Connection,
    user_id: &str,
    goal_id: &str,
    week_start: &str,
) -> Result<Option<WeeklyTarget>> {
    find_week_target(conn, user_id, week_start, Some(goal_id))
}

fn find_week_target(
    conn: &Connection,
    user_id: &str,
    week_start: &str,
    goal_id: Option<&str>,
) -> Result<Option<WeeklyTarget>> {
    conn.query_row(
        "SELECT week_start,calories,protein_g,fat_g,carbohydrate_g,fibre_g FROM targets
        WHERE user_id=?1 AND week_start=?2 AND (?3 IS NULL OR goal_id=?3) AND deleted_at IS NULL
         ORDER BY updated_at DESC, id DESC LIMIT 1",
        params![user_id, week_start, goal_id],
        |row| {
            Ok(WeeklyTarget {
                week_start: row.get(0)?,
                calories: row.get(1)?,
                protein_g: row.get(2)?,
                fat_g: row.get(3)?,
                carbohydrate_g: row.get(4)?,
                fibre_g: row.get(5)?,
            })
        },
    )
    .optional()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_in_memory;

    #[test]
    fn program_targets_are_validated_and_preserved_in_history() {
        let mut conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        let prior = tracker_core::expenditure::Prior::new(2400.0, 480.0).unwrap();
        for invalid in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(
                start_program_with_target(
                    &mut conn,
                    "user",
                    Some(-0.5),
                    None,
                    1.5,
                    0.8,
                    "2026-01-01",
                    prior,
                    Some(invalid)
                )
                .is_err()
            );
            assert!(current(&conn, "user").unwrap().is_none());
        }
        start_program_with_target(
            &mut conn,
            "user",
            Some(-0.5),
            None,
            1.5,
            0.8,
            "2026-01-01",
            prior,
            Some(70.0),
        )
        .unwrap();
        assert_eq!(
            current(&conn, "user").unwrap().unwrap().target_weight_kg,
            Some(70.0)
        );
        start_program_with_target(
            &mut conn,
            "user",
            Some(0.0),
            None,
            1.5,
            0.8,
            "2026-02-01",
            prior,
            Some(72.0),
        )
        .unwrap();
        let history = crate::programs::timeline(&conn, "user", "2026-02-02").unwrap();
        assert_eq!(
            history[0].goal.as_ref().unwrap().target_weight_kg,
            Some(70.0)
        );
        assert_eq!(
            history[1].goal.as_ref().unwrap().target_weight_kg,
            Some(72.0)
        );
    }

    #[test]
    fn goal_changes_preserve_weekly_history() {
        let mut conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO weigh_ins(id,user_id,measured_at,local_date,time_zone,kg)
            VALUES ('first','user','2026-01-01T12:00:00Z','2026-01-01','UTC',80)",
            [],
        )
        .unwrap();
        let first_id = set_goal(&mut conn, "user", -0.5, 1.5, 0.8).unwrap();
        let first = check_in(&conn, "user", "2026-01-05", 2500.0, 80.0).unwrap();
        assert_eq!(first.calories, 1950.0);
        set_goal(&mut conn, "user", 0.0, 1.5, 0.8).unwrap();
        assert_ne!(current(&conn, "user").unwrap().unwrap().id, first_id);
        assert_eq!(for_week(&conn, "user", "2026-01-05").unwrap(), Some(first));
        assert_eq!(
            check_in(&conn, "user", "2026-01-12", 2500.0, 80.0)
                .unwrap()
                .calories,
            2500.0
        );
        set_percent_goal(&mut conn, "user", -0.5, 1.5, 0.8).unwrap();
        let percentage = check_in(&conn, "user", "2026-01-19", 2500.0, 80.0).unwrap();
        assert_eq!(percentage.calories, 2060.0);
        assert_eq!(
            current(&conn, "user").unwrap().unwrap().rate_percent_week,
            Some(-0.5)
        );
    }
}
