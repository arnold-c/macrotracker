//! Non-overlapping dated programs, including the implicit maintenance interval.
use crate::goals::Goal;
use rusqlite::{Connection, OptionalExtension, Result, params};

#[derive(Debug, Clone, serde::Serialize)]
pub struct Program {
    pub id: String,
    pub started_on: String,
    pub ended_on: Option<String>,
    pub goal: Option<Goal>,
}

pub fn timeline(conn: &Connection, user_id: &str, through: &str) -> Result<Vec<Program>> {
    let mut programs = conn.prepare("SELECT id,rate_kg_week,protein_g_kg,fat_g_kg,rate_percent_week,started_on,prior_mean,prior_sd,ended_on FROM goals WHERE user_id=?1 AND deleted_at IS NULL AND started_on<=?2 ORDER BY started_on,id")?
        .query_map(params![user_id,through], |row| {
            let goal = Goal { id: row.get(0)?, rate_kg_week: row.get(1)?, protein_g_kg: row.get(2)?, fat_g_kg: row.get(3)?, rate_percent_week: row.get(4)?, started_on: row.get(5)?, prior_mean: row.get(6)?, prior_sd: row.get(7)? };
            Ok(Program { id: goal.id.clone(), started_on: goal.started_on.clone(), ended_on: row.get(8)?, goal: Some(goal) })
        })?.collect::<Result<Vec<_>>>()?;
    let first: Option<String> = conn.query_row("SELECT MIN(day) FROM (
        SELECT local_date AS day FROM log_entries WHERE user_id=?1 AND deleted_at IS NULL
        UNION ALL SELECT local_date FROM weigh_ins WHERE user_id=?1 AND deleted_at IS NULL
        UNION ALL SELECT local_date FROM logged_days WHERE user_id=?1 AND deleted_at IS NULL)
        WHERE day<=?2", params![user_id,through], |row| row.get(0))?;
    if let Some(first) = first.as_ref() {
        if programs.first().is_none_or(|program| first < &program.started_on) {
            let ended_on = programs.first().map(|program| conn.query_row("SELECT date(?1,'-1 day')", [&program.started_on], |row| row.get(0))).transpose()?;
            programs.insert(0, Program { id: "default".into(), started_on: first.clone(), ended_on, goal: None });
        }
    }
    // Legacy programs may precede the time series by years; display actual data coverage.
    for program in &mut programs {
        if program.started_on == "0001-01-01" {
            if let Some(first) = &first { program.started_on = first.clone(); }
        }
    }
    Ok(programs)
}

pub fn for_date(conn: &Connection, user_id: &str, date: &str) -> Result<Option<Program>> {
    Ok(timeline(conn, user_id, date)?.into_iter().rev().find(|p| p.started_on.as_str() <= date && p.ended_on.as_deref().is_none_or(|end| date <= end)))
}

pub fn default_prior(conn: &Connection, user_id: &str) -> Result<Option<tracker_core::expenditure::Prior>> {
    conn.query_row("SELECT mean,sd FROM default_program_priors WHERE user_id=?1", [user_id], |row| {
        Ok(tracker_core::expenditure::Prior { mean: row.get(0)?, sd: row.get(1)? })
    }).optional()
}

pub fn freeze_default_prior(conn: &Connection, user_id: &str, prior: tracker_core::expenditure::Prior) -> Result<()> {
    conn.execute("INSERT OR IGNORE INTO default_program_priors(user_id,mean,sd) VALUES (?1,?2,?3)", params![user_id,prior.mean,prior.sd])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn default_interval_and_archived_programs_cover_history() {
        let mut conn = crate::open_in_memory().unwrap();
        conn.execute_batch("INSERT INTO users(id) VALUES ('user');
            INSERT INTO weigh_ins(id,user_id,measured_at,local_date,time_zone,kg)
            VALUES ('weight','user','2026-01-01T12:00:00Z','2026-01-01','UTC',80);").unwrap();
        let initial = timeline(&conn,"user","2026-02-01").unwrap();
        assert_eq!(initial[0].id,"default");
        assert_eq!(initial[0].started_on,"2026-01-01");
        assert_eq!(initial[0].ended_on,None);
        let prior = tracker_core::expenditure::Prior::new(2400.0,480.0).unwrap();
        let first = crate::goals::start_program(&mut conn,"user",Some(0.0),None,1.5,0.8,"2026-01-10",prior).unwrap();
        let second = crate::goals::start_program(&mut conn,"user",Some(-0.25),None,1.5,0.8,"2026-01-20",prior).unwrap();
        let history = timeline(&conn,"user","2026-02-01").unwrap();
        assert_eq!(history.len(),3);
        assert_eq!(history[0].ended_on.as_deref(),Some("2026-01-09"));
        assert_eq!(history[1].id,first);
        assert_eq!(history[1].ended_on.as_deref(),Some("2026-01-19"));
        assert_eq!(history[2].id,second);
        assert_eq!(for_date(&conn,"user","2026-01-15").unwrap().unwrap().id,first);
        assert_eq!(for_date(&conn,"user","2026-01-20").unwrap().unwrap().id,second);
        assert!(for_date(&conn,"user","2025-12-31").unwrap().is_none());
        assert!(crate::goals::start_program(&mut conn,"user",Some(0.0),None,1.5,0.8,"2026-01-19",prior).is_err());
        assert_eq!(crate::goals::current(&conn,"user").unwrap().unwrap().id,second);
    }
    #[test]
    fn default_prior_is_frozen() {
        let conn = crate::open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')",[]).unwrap();
        let prior = tracker_core::expenditure::Prior::new(2400.0,480.0).unwrap();
        freeze_default_prior(&conn,"user",prior).unwrap();
        freeze_default_prior(&conn,"user",tracker_core::expenditure::Prior::new(3000.0,600.0).unwrap()).unwrap();
        assert_eq!(default_prior(&conn,"user").unwrap(),Some(prior));
    }
}
