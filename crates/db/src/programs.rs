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

pub fn first_recorded_day(conn: &Connection, user_id: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT first_day FROM program_coverage WHERE user_id=?1",
            [user_id],
            |row| row.get(0),
        )
        .optional()?
        .flatten())
}

pub fn timeline(conn: &Connection, user_id: &str, through: &str) -> Result<Vec<Program>> {
    let mut programs = conn.prepare("SELECT id,rate_kg_week,protein_g_kg,fat_g_kg,rate_percent_week,started_on,prior_mean,prior_sd,ended_on,target_weight_kg FROM goals WHERE user_id=?1 AND deleted_at IS NULL AND superseded=0 AND started_on<=?2 ORDER BY started_on,id")?
        .query_map(params![user_id,through], |row| {
            let goal = Goal { id: row.get(0)?, rate_kg_week: row.get(1)?, protein_g_kg: row.get(2)?, fat_g_kg: row.get(3)?, rate_percent_week: row.get(4)?, started_on: row.get(5)?, prior_mean: row.get(6)?, prior_sd: row.get(7)?, target_weight_kg: row.get(9)? };
            Ok(Program { id: goal.id.clone(), started_on: goal.started_on.clone().expect("dated query"), ended_on: row.get(8)?, goal: Some(goal) })
        })?.collect::<Result<Vec<_>>>()?;
    let first: Option<String> = conn.query_row(
        "SELECT MIN(day) FROM (
        SELECT local_date AS day FROM log_entries WHERE user_id=?1 AND deleted_at IS NULL
        UNION ALL SELECT local_date FROM weigh_ins WHERE user_id=?1 AND deleted_at IS NULL
        UNION ALL SELECT local_date FROM logged_days WHERE user_id=?1 AND deleted_at IS NULL)
        WHERE day<=?2",
        params![user_id, through],
        |row| row.get(0),
    )?;
    if let Some(first) = first.as_ref() {
        if programs
            .first()
            .is_none_or(|program| first < &program.started_on)
        {
            let ended_on = programs
                .first()
                .map(|program| {
                    conn.query_row("SELECT date(?1,'-1 day')", [&program.started_on], |row| {
                        row.get(0)
                    })
                })
                .transpose()?;
            programs.insert(
                0,
                Program {
                    id: "default".into(),
                    started_on: first.clone(),
                    ended_on,
                    goal: None,
                },
            );
        }
    }
    Ok(programs)
}

pub fn for_date(conn: &Connection, user_id: &str, date: &str) -> Result<Option<Program>> {
    Ok(timeline(conn, user_id, date)?.into_iter().rev().find(|p| {
        p.started_on.as_str() <= date && p.ended_on.as_deref().is_none_or(|end| date <= end)
    }))
}

/// Edit only the progress target of an active or archived explicit program.
/// This does not reset inference or change weekly check-in targets.
pub fn set_target_weight(conn: &Connection, user_id: &str, id: &str, kg: f64) -> Result<bool> {
    if !kg.is_finite() || kg <= 0.0 {
        return Err(rusqlite::Error::InvalidParameterName(
            "target_weight_kg".into(),
        ));
    }
    Ok(conn.execute(
        "UPDATE goals SET target_weight_kg=?3,
         updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')
         WHERE id=?1 AND user_id=?2 AND deleted_at IS NULL AND superseded=0",
        params![id, user_id, kg],
    )? > 0)
}

/// Undo a mistaken program, preserving diary/weight data and closing gaps.
/// The predecessor (or implicit default) absorbs its interval. Later starts
/// and frozen priors remain unchanged; the deleted program's targets are retired.
pub fn delete(conn: &mut Connection, user_id: &str, id: &str) -> Result<bool> {
    let tx = conn.transaction()?;
    let changed = tx.execute(
        "UPDATE goals SET deleted_at=strftime('%Y-%m-%dT%H:%M:%fZ','now'),
         updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')
         WHERE id=?1 AND user_id=?2 AND deleted_at IS NULL AND superseded=0",
        params![id, user_id],
    )?;
    if changed == 0 {
        return Ok(false);
    }
    tx.execute(
        "UPDATE targets SET deleted_at=strftime('%Y-%m-%dT%H:%M:%fZ','now'),
         updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')
         WHERE goal_id=?1 AND user_id=?2 AND deleted_at IS NULL",
        params![id, user_id],
    )?;
    let surviving = tx.prepare(
        "SELECT id,started_on FROM goals WHERE user_id=?1 AND deleted_at IS NULL AND superseded=0 AND started_on IS NOT NULL ORDER BY started_on,id",
    )?.query_map([user_id], |row| Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?)))?
        .collect::<Result<Vec<_>>>()?;
    for (index, (id, _)) in surviving.iter().enumerate() {
        let next_start = surviving.get(index + 1).map(|(_, start)| start.as_str());
        tx.execute(
            "UPDATE goals SET ended_on=date(?1,'-1 day'),
             updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?2 AND user_id=?3",
            params![next_start, id, user_id],
        )?;
    }
    tx.commit()?;
    Ok(true)
}

pub fn default_prior(
    conn: &Connection,
    user_id: &str,
) -> Result<Option<tracker_core::expenditure::Prior>> {
    conn.query_row(
        "SELECT mean,sd FROM default_program_priors WHERE user_id=?1",
        [user_id],
        |row| {
            Ok(tracker_core::expenditure::Prior {
                mean: row.get(0)?,
                sd: row.get(1)?,
            })
        },
    )
    .optional()
}

/// Persist an owned program's first prior, retaining the legacy null-mean guard.
/// Uses the caller's connection/transaction; never commits independently.
pub fn freeze_program_prior(
    conn: &Connection,
    user_id: &str,
    goal_id: &str,
    prior: tracker_core::expenditure::Prior,
) -> Result<()> {
    conn.execute(
        "UPDATE goals SET prior_mean=?1,prior_sd=?2 WHERE id=?3 AND user_id=?4 AND prior_mean IS NULL",
        params![prior.mean, prior.sd, goal_id, user_id],
    )?;
    Ok(())
}

pub fn freeze_default_prior(
    conn: &Connection,
    user_id: &str,
    prior: tracker_core::expenditure::Prior,
) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO default_program_priors(user_id,mean,sd) VALUES (?1,?2,?3)",
        params![user_id, prior.mean, prior.sd],
    )?;
    Ok(())
}

#[cfg(test)]
#[path = "program_invariant_tests.rs"]
mod invariant_tests;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn target_edits_preserve_archived_programs_and_check_ins() {
        let mut conn = crate::open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('owner'),('other')", [])
            .unwrap();
        let prior = tracker_core::expenditure::Prior::new(2400.0, 480.0).unwrap();
        let id = crate::goals::start_program(
            &mut conn,
            &crate::goals::ProgramInput {
                start: crate::goals::ProgramStart::Confirmed {
                    started_on: "2026-01-01",
                    prior: prior,
                    target_weight_kg: None,
                },
                ..crate::goals::ProgramInput::configuration("owner", Some(-0.5), None, 1.5, 0.8)
            },
        )
        .unwrap();
        let target = crate::goals::check_in(
            &conn,
            &crate::goals::CheckInInput::boundary("owner", "2026-01-05", 2400.0, 80.0),
        )
        .unwrap();
        crate::goals::start_program(
            &mut conn,
            &crate::goals::ProgramInput {
                start: crate::goals::ProgramStart::Confirmed {
                    started_on: "2026-02-01",
                    prior: prior,
                    target_weight_kg: None,
                },
                ..crate::goals::ProgramInput::configuration("owner", Some(0.0), None, 1.5, 0.8)
            },
        )
        .unwrap();
        let before = timeline(&conn, "owner", "2026-02-02").unwrap();
        for invalid in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(set_target_weight(&conn, "owner", &id, invalid).is_err());
        }
        assert!(!set_target_weight(&conn, "other", &id, 75.0).unwrap());
        assert!(!set_target_weight(&conn, "owner", "missing", 75.0).unwrap());
        assert!(set_target_weight(&conn, "owner", &id, 75.0).unwrap());
        assert!(set_target_weight(&conn, "owner", &id, 74.0).unwrap());
        let after = timeline(&conn, "owner", "2026-02-02").unwrap();
        let mut expected = before[0].goal.clone().unwrap();
        expected.target_weight_kg = Some(74.0);
        assert_eq!(after[0].goal, Some(expected));
        assert_eq!(after[0].ended_on, before[0].ended_on);
        assert_eq!(after[1].goal, before[1].goal);
        assert_eq!(
            crate::goals::for_week(&conn, "owner", "2026-01-05").unwrap(),
            Some(target)
        );
        assert!(delete(&mut conn, "owner", &id).unwrap());
        assert!(!set_target_weight(&conn, "owner", &id, 73.0).unwrap());
    }

    #[test]
    fn default_interval_and_archived_programs_cover_history() {
        let mut conn = crate::open_in_memory().unwrap();
        conn.execute_batch(
            "INSERT INTO users(id) VALUES ('user');
            INSERT INTO weigh_ins(id,user_id,measured_at,local_date,time_zone,kg)
            VALUES ('weight','user','2026-01-01T12:00:00Z','2026-01-01','UTC',80);",
        )
        .unwrap();
        let initial = timeline(&conn, "user", "2026-02-01").unwrap();
        assert_eq!(initial[0].id, "default");
        assert_eq!(initial[0].started_on, "2026-01-01");
        assert_eq!(initial[0].ended_on, None);
        let prior = tracker_core::expenditure::Prior::new(2400.0, 480.0).unwrap();
        let first = crate::goals::start_program(
            &mut conn,
            &crate::goals::ProgramInput {
                start: crate::goals::ProgramStart::Confirmed {
                    started_on: "2026-01-10",
                    prior: prior,
                    target_weight_kg: None,
                },
                ..crate::goals::ProgramInput::configuration("user", Some(0.0), None, 1.5, 0.8)
            },
        )
        .unwrap();
        let second = crate::goals::start_program(
            &mut conn,
            &crate::goals::ProgramInput {
                start: crate::goals::ProgramStart::Confirmed {
                    started_on: "2026-01-20",
                    prior: prior,
                    target_weight_kg: None,
                },
                ..crate::goals::ProgramInput::configuration("user", Some(-0.25), None, 1.5, 0.8)
            },
        )
        .unwrap();
        let history = timeline(&conn, "user", "2026-02-01").unwrap();
        assert_eq!(history.len(), 3);
        assert_eq!(history[0].ended_on.as_deref(), Some("2026-01-09"));
        assert_eq!(history[1].id, first);
        assert_eq!(history[1].ended_on.as_deref(), Some("2026-01-19"));
        assert_eq!(history[2].id, second);
        assert_eq!(
            for_date(&conn, "user", "2026-01-15").unwrap().unwrap().id,
            first
        );
        assert_eq!(
            for_date(&conn, "user", "2026-01-20").unwrap().unwrap().id,
            second
        );
        assert!(for_date(&conn, "user", "2025-12-31").unwrap().is_none());
        assert!(
            crate::goals::start_program(
                &mut conn,
                &crate::goals::ProgramInput {
                    start: crate::goals::ProgramStart::Confirmed {
                        started_on: "2026-01-19",
                        prior: prior,
                        target_weight_kg: None
                    },
                    ..crate::goals::ProgramInput::configuration("user", Some(0.0), None, 1.5, 0.8)
                }
            )
            .is_err()
        );
        assert_eq!(
            crate::goals::current(&conn, "user").unwrap().unwrap().id,
            second
        );
    }
    #[test]
    fn deleting_first_middle_or_last_program_repairs_intervals_without_deleting_logs() {
        for deleted_index in 0..3 {
            let mut conn = crate::open_in_memory().unwrap();
            conn.execute_batch("INSERT INTO users(id) VALUES ('user'),('other');
                INSERT INTO foods(id,source,name) VALUES ('food','custom','Food');
                INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone)
                VALUES ('entry','user','food',1,100,'2026-01-01T12:00:00Z','2026-01-01','UTC');
                INSERT INTO weigh_ins(id,user_id,measured_at,local_date,time_zone,kg)
                VALUES ('weight','user','2026-01-01T12:00:00Z','2026-01-01','UTC',80);").unwrap();
            let prior = tracker_core::expenditure::Prior::new(2400.0, 480.0).unwrap();
            let mut ids = Vec::new();
            for start in ["2026-01-10", "2026-01-20", "2026-01-30"] {
                ids.push(
                    crate::goals::start_program(
                        &mut conn,
                        &crate::goals::ProgramInput {
                            start: crate::goals::ProgramStart::Confirmed {
                                started_on: start,
                                prior: prior,
                                target_weight_kg: None,
                            },
                            ..crate::goals::ProgramInput::configuration(
                                "user",
                                Some(0.0),
                                None,
                                1.5,
                                0.8,
                            )
                        },
                    )
                    .unwrap(),
                );
                crate::goals::check_in(
                    &conn,
                    &crate::goals::CheckInInput::boundary("user", start, 2400.0, 80.0),
                )
                .unwrap();
            }
            if deleted_index == 0 {
                conn.execute_batch(
                    "CREATE TEMP TRIGGER fail_repair BEFORE UPDATE ON goals
                    WHEN NEW.deleted_at IS NULL BEGIN SELECT RAISE(ABORT,'repair failed'); END;",
                )
                .unwrap();
                assert!(delete(&mut conn, "user", &ids[deleted_index]).is_err());
                assert_eq!(timeline(&conn, "user", "2026-02-01").unwrap().len(), 4);
                let live_targets: usize = conn
                    .query_row(
                        "SELECT count(*) FROM targets WHERE deleted_at IS NULL",
                        [],
                        |r| r.get(0),
                    )
                    .unwrap();
                assert_eq!(live_targets, 3);
                conn.execute_batch("DROP TRIGGER fail_repair;").unwrap();
            }
            assert!(!delete(&mut conn, "other", &ids[deleted_index]).unwrap());
            assert!(!delete(&mut conn, "user", "default").unwrap());
            assert!(delete(&mut conn, "user", &ids[deleted_index]).unwrap());
            assert!(!delete(&mut conn, "user", &ids[deleted_index]).unwrap());
            let remaining = timeline(&conn, "user", "2026-02-01").unwrap();
            assert_eq!(remaining.len(), 3);
            assert_eq!(remaining[0].id, "default");
            match deleted_index {
                0 => assert_eq!(remaining[0].ended_on.as_deref(), Some("2026-01-19")),
                1 => assert_eq!(remaining[1].ended_on.as_deref(), Some("2026-01-29")),
                _ => assert_eq!(
                    crate::goals::current(&conn, "user").unwrap().unwrap().id,
                    ids[1]
                ),
            }
            assert!(remaining.last().unwrap().ended_on.is_none());
            assert!(
                remaining
                    .iter()
                    .filter_map(|p| p.goal.as_ref())
                    .all(|g| g.prior_mean == Some(2400.0))
            );
            let target_count: usize = conn
                .query_row(
                    "SELECT count(*) FROM targets WHERE user_id='user' AND deleted_at IS NULL",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(target_count, 2);
            assert_eq!(
                crate::diary::entries_for_day(&conn, "user", "2026-01-01")
                    .unwrap()
                    .len(),
                1
            );
            assert_eq!(crate::weigh_ins::list(&conn, "user").unwrap().len(), 1);
            for id in ids.iter().filter(|id| **id != ids[deleted_index]) {
                assert!(delete(&mut conn, "user", id).unwrap());
            }
            let restored = timeline(&conn, "user", "2026-02-01").unwrap();
            assert_eq!(restored.len(), 1);
            assert_eq!(restored[0].id, "default");
            assert!(restored[0].ended_on.is_none());
            assert!(crate::goals::current(&conn, "user").unwrap().is_none());
        }
    }

    #[test]
    fn program_prior_is_owned_frozen_and_uses_callers_transaction() {
        let mut conn = crate::open_in_memory().unwrap();
        conn.execute_batch(
            "INSERT INTO users(id) VALUES ('owner'),('other');
            INSERT INTO goals(id,user_id,rate_kg_week,protein_g_kg,fat_g_kg,started_on,ended_on)
            VALUES ('goal','owner',0,1.5,0.8,'2026-01-01','2026-01-31'),
                   ('rollback','owner',0,1.5,0.8,'2026-02-01',NULL);",
        )
        .unwrap();
        let first = tracker_core::expenditure::Prior::new(2400.0, 480.0).unwrap();
        freeze_program_prior(&conn, "other", "goal", first).unwrap();
        let read = |conn: &Connection, id: &str| -> (Option<f64>, Option<f64>) {
            conn.query_row(
                "SELECT prior_mean,prior_sd FROM goals WHERE id=?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap()
        };
        assert_eq!(read(&conn, "goal"), (None, None));
        freeze_program_prior(&conn, "owner", "goal", first).unwrap();
        freeze_program_prior(
            &conn,
            "owner",
            "goal",
            tracker_core::expenditure::Prior::new(2600.0, 520.0).unwrap(),
        )
        .unwrap();
        assert_eq!(read(&conn, "goal"), (Some(2400.0), Some(480.0)));
        {
            let tx = conn.transaction().unwrap();
            freeze_program_prior(&tx, "owner", "rollback", first).unwrap();
            assert_eq!(read(&tx, "rollback"), (Some(2400.0), Some(480.0)));
        }
        assert_eq!(read(&conn, "rollback"), (None, None));
        conn.execute("UPDATE goals SET prior_sd=NULL WHERE id='goal'", [])
            .unwrap();
        freeze_program_prior(&conn, "owner", "goal", first).unwrap();
        assert_eq!(read(&conn, "goal"), (Some(2400.0), None));
    }

    #[test]
    fn default_prior_is_frozen() {
        let conn = crate::open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        let prior = tracker_core::expenditure::Prior::new(2400.0, 480.0).unwrap();
        freeze_default_prior(&conn, "user", prior).unwrap();
        freeze_default_prior(
            &conn,
            "user",
            tracker_core::expenditure::Prior::new(3000.0, 600.0).unwrap(),
        )
        .unwrap();
        assert_eq!(default_prior(&conn, "user").unwrap(), Some(prior));
    }
}
